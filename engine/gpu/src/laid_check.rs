// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The laid rule's checks (docs/notes/coplanar-faces.md, "Faces laid on a surface"): which faces `resources::flats_laid`
//! and `laid_on` take and which they leave, their order, and how much nearer they are drawn (`lift_share`). `laid_census`
//! and `laid_on_cost` read the prepared data and run by hand (`SH_RECORDS=... cargo test --release -p engine-gpu --lib
//! laid_ -- --ignored --nocapture`).
use engine::assets::{Mesh, MeshPart};
use engine::scene::Transform;

use super::{OnRoom, Order, Placed, PlacedFlat, Raised, box_of, faces_under, laid_on, lift_share, marks_on, order_laid, planes_round};
use crate::resources::{self, Flat, IN_PLANE, LAID_DEEPEST, ORDER_STEP, SAME_WAY, flats_laid, triangles_overlap};

/// The game's unit (metres).
const UNIT: f32 = 1.0 / 256.0;

/// A mesh of upright squares, each (middle x and y, half its side, how far behind z = 0, layer's place, group), all
/// seen from the front (from z below 0), each a part of its own, in the hand-over's order.
fn squares(list: &[(f32, f32, f32, f32, u8, u16)]) -> Mesh {
    let mut m = Mesh::default();
    for (n, &(x, y, half, z, behind, group)) in list.iter().enumerate() {
        for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            m.positions.extend([x + a * half, y + b * half, z]);
        }
        let c = n as u32 * 4;
        m.indices.extend([c, c + 1, c + 2, c + 2, c + 1, c + 3]);
        m.parts.push(MeshPart { material: 0, first: n as u32 * 6, count: 6, group, behind });
    }
    m
}

/// How far each square of `squares` is drawn from its own plane, and its stack.
fn drawn(m: &Mesh) -> Vec<(f32, u8)> {
    let (flats, _, _, restacked) = flats_laid(m);
    let lift = |unit: u32| flats.iter().flat_map(|f| &f.patches).find(|p| p.sheet + 1 == unit).map_or(0.0, |p| p.lift.abs());
    let of = |first: usize| restacked.iter().find(|r| r.first == first).map_or((0.0, 0), |r| (lift(r.unit), r.stack));
    (0..m.parts.len())
        .map(|n| {
            assert_eq!(of(n * 6), of(n * 6 + 3), "a square's two halves are drawn alike");
            of(n * 6)
        })
        .collect()
}

const WALL: (f32, f32, f32, f32, u8, u16) = (0.0, 0.0, 2.0, 0.0, 99, 0);

#[test]
fn a_notice_a_little_behind_its_wall_is_drawn_on_it() {
    let m = squares(&[WALL, (0.5, 0.5, 0.2, UNIT, 2, 7)]);
    assert_eq!(drawn(&m), [(0.0, 0), (UNIT, 1)]);
    let laid: Vec<_> = flats_laid(&m).0.into_iter().flat_map(|f| f.laid).collect();
    assert_eq!(laid.len(), 1);
    assert_eq!(laid[0].on, [0], "it lies on the wall's group");
}

#[test]
fn a_face_not_wholly_under_a_farther_layers_is_left_where_it_is() {
    // Half out from under the wall; in front of it; behind a wall of its own layer; behind a nearer layer's.
    for piece in [(2.0, 0.0, 0.2, UNIT, 2, 0), (0.0, 0.0, 0.2, -UNIT, 2, 0), (0.0, 0.0, 0.2, UNIT, 99, 0)] {
        assert_eq!(drawn(&squares(&[WALL, piece]))[1], (0.0, 0), "{piece:?}");
    }
}

#[test]
fn only_a_face_within_the_limit_and_its_layers_steps_is_laid() {
    // 31 units (12.1 cm) behind a far layer's wall: laid; 32 (12.5 cm, the limit) and 3 m: things behind it.
    for (units, laid) in [(26.0, true), (31.0, true), (32.0, false), (38.0, false), (400.0, false), (768.0, false)] {
        let d = units * UNIT;
        assert_eq!(drawn(&squares(&[WALL, (0.0, 0.0, 0.2, d, 2, 0)]))[1].0, if laid { d } else { 0.0 }, "{units} units");
    }
    // Two steps between the layers: 6.25 cm at most.
    for (units, laid) in [(15.0, true), (16.0, false), (20.0, false)] {
        let d = units * UNIT;
        assert_eq!(drawn(&squares(&[(0.0, 0.0, 2.0, 0.0, 4, 0), (0.0, 0.0, 0.2, d, 2, 0)]))[1].0, if laid { d } else { 0.0 }, "{units} units");
    }
}

/// A strip 1.2 cm wide and 18 cm high, as the bevels of the motel's door locks (ER0101): laid while it lies less deep than
/// it is wide; deeper, it is an edge of the solid thing behind the surface and stays there with the rest of it.
#[test]
fn a_solid_things_narrow_edge_is_not_laid() {
    for (units, laid) in [(2.0, true), (3.0, true), (4.0, false), (30.0, false)] {
        let d = units * UNIT;
        let mut m = squares(&[WALL, (0.0, 0.0, 0.006, d, 2, 0)]);
        m.positions.chunks_exact_mut(3).skip(4).for_each(|p| p[1] *= 15.0);
        assert_eq!(drawn(&m)[1].0, if laid { d } else { 0.0 }, "{units} units");
    }
}

#[test]
fn a_face_at_a_slant_to_its_wall_is_not_laid() {
    // One corner row half a unit deeper than the other: 0.28 degrees, within one way but at no one distance.
    let mut m = squares(&[WALL, (0.0, 0.0, 0.2, UNIT, 2, 0)]);
    for c in [5, 7] {
        m.positions[c * 3 + 2] += UNIT / 2.0;
    }
    assert_eq!(drawn(&m)[1], (0.0, 0));
}

#[test]
fn laid_faces_keep_the_games_order() {
    // One layer, two depths: the deeper is filed farther and ends under, whichever was handed over first.
    for (first, second) in [(10.0, 2.0), (2.0, 10.0)] {
        let d = drawn(&squares(&[WALL, (0.0, 0.0, 0.3, first * UNIT, 2, 0), (0.0, 0.0, 0.3, second * UNIT, 2, 0)]));
        assert_eq!((d[1].1 < d[2].1, d[1].1.abs_diff(d[2].1)), (first > second, 1), "{first} and {second} units");
    }
    // The wall's own piece, in its plane, over one of its layer laid from behind.
    let mut m = squares(&[WALL, (0.0, 0.0, 0.3, 0.0, 2, 0), (0.0, 0.0, 0.3, 3.0 * UNIT, 2, 0)]);
    m.stacks = [0, 1, 0].iter().flat_map(|&s| [s; 4]).collect();
    let d = drawn(&m);
    assert_eq!((d[1].1, d[2]), (2, (3.0 * UNIT, 1)));
    // One layer, one depth: the earlier face on top, as the converter's stacks have it.
    let d = drawn(&squares(&[WALL, (0.0, 0.0, 0.3, UNIT, 2, 0), (0.1, 0.0, 0.3, UNIT, 2, 0)]));
    assert_eq!((d[1].1, d[2].1), (2, 1));
    // The nearer layer over the farther.
    let d = drawn(&squares(&[WALL, (0.0, 0.0, 0.3, UNIT, 0, 0), (0.0, 0.0, 0.3, UNIT, 4, 0)]));
    assert_eq!((d[1].1, d[2].1), (2, 1));
}

#[test]
fn a_laid_face_is_drawn_at_its_surfaces_depth_on_every_ray() {
    let n = [0.0, 0.0, 1.0];
    let (surface, own) = (0.0f32, 0.1f32);
    for eye in [[0.0, 0.0, -3.0], [5.0, 1.0, -0.2]] {
        let share = lift_share(eye, n, surface, own);
        for on in [[0.3, 0.4, own], [-2.0, 0.0, own]] {
            assert!((eye[2] + (on[2] - eye[2]) * share - surface).abs() < 1e-6);
        }
    }
    // The eye in its plane, between it and the surface, or on the surface: its own depth.
    for z in [own, 0.05, 0.0] {
        assert_eq!(lift_share([0.0, 0.0, z], n, surface, own), 1.0);
    }
}

#[test]
fn a_laid_face_hides_where_the_original_files_it_behind_its_wall() {
    // A piece 6 units behind a wall two steps farther (6.25 cm of reach), its wall 1 m square.
    let m = squares(&[(0.0, 0.0, 0.5, 0.0, 2, 0), (0.0, 0.0, 0.1, 6.0 * UNIT, 0, 0)]);
    let laid = flats_laid(&m).0.into_iter().flat_map(|f| f.laid).collect::<Vec<_>>();
    assert_eq!(laid.len(), 1, "a square is one laid face");
    let f = laid[0].filed;
    assert_eq!(f.steps, 2);
    let toward = |eye: [f32; 3]| {
        let l = eye.iter().map(|v| v * v).sum::<f32>().sqrt();
        (eye, eye.map(|v| -v / l))
    };
    let (eye, way) = toward([0.0, 0.0, -3.0]);
    assert!(resources::filed_over(&f, eye, way), "straight on: over it");
    // Far off along a wall of its own size, the piece's far edge is filed behind the wall's: hidden.
    let small = resources::Filed { cover: f.face.map(|c| [c[0], c[1], 0.0]), face: f.face.map(|c| [c[0] + 0.1, c[1], c[2]]), ..f };
    let (eye, way) = toward([-3.0, 0.0, -0.3]);
    assert!(!resources::filed_over(&small, eye, way), "nearly edge on: behind it");
}

#[test]
fn a_quad_is_laid_whole_or_not_at_all() {
    // One corner of the second half a unit deeper: the first half alone lies at one distance.
    let mut m = squares(&[WALL, (0.0, 0.0, 0.2, UNIT, 2, 0)]);
    m.positions[7 * 3 + 2] += UNIT;
    assert_eq!(drawn(&m)[1], (0.0, 0));
}

/// `room` placed by `world` as the one room of a picture showing `shown`.
fn one_room(room: &Mesh, world: &Transform, shown: &[u16]) -> (Placed, Vec<Flat>) {
    let flats = flats_laid(room).0;
    let mut placed = Placed { shown: vec![shown.to_vec()], ..Placed::default() };
    for (source, f) in flats.iter().enumerate() {
        placed.flats.push((0, 0, PlacedFlat { source, ..PlacedFlat::of(f, world) }));
    }
    placed.boxes.push((box_of(placed.flats.iter().map(|f| &f.2.bounds)), 0..placed.flats.len()));
    (placed, flats)
}

/// `model`'s patches placed by `world` and laid on the room's.
fn laid_there(model: &Mesh, world: &Transform, placed: &Placed, flats: &[Flat]) -> Vec<OnRoom> {
    let of: Vec<PlacedFlat> = flats_laid(model).0.iter().map(|f| PlacedFlat::of(f, world)).collect();
    let round = planes_round(placed, &box_of(of.iter().map(|f| &f.bounds)));
    of.iter().flat_map(|f| f.patches().iter().filter_map(|(p, b)| laid_on(f, p, &b.get(), placed, &round, |_, n| &flats[n].surface))).collect()
}

/// Turned `degrees` about the upright, at `at`.
fn turned(degrees: f32, at: [f32; 3]) -> Transform {
    let (s, c) = degrees.to_radians().sin_cos();
    Transform { rotation: [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]], translation: at }
}

#[test]
fn a_models_sheet_is_laid_on_a_rooms_wall_wherever_they_stand() {
    // The hospital's paper map: a model four units behind a wall (its two units of it seen from any place in the game).
    let map = squares(&[(0.0, 0.0, 0.3, 4.0 * UNIT, 2, 0)]);
    for (degrees, at) in [(0.0, [0.0; 3]), (90.0, [40.0, 0.0, 160.0]), (31.0, [203.0, -2.0, -317.0])] {
        let there = turned(degrees, at);
        let (placed, flats) = one_room(&squares(&[WALL]), &there, &[0]);
        let on = laid_there(&map, &there, &placed, &flats);
        assert_eq!(on.len(), 2, "both halves of the map, {degrees} degrees at {at:?}");
        assert!((on[0].patch.lift.abs() - 4.0 * UNIT).abs() < IN_PLANE);
        // The wall's group not in the picture: nothing to lie on.
        let hidden = Placed { shown: vec![vec![3]], ..placed };
        assert!(laid_there(&map, &there, &hidden, &flats).is_empty());
    }
    // Turned a little to the wall, far from the world's middle: at no one distance, so not laid.
    let (placed, flats) = one_room(&squares(&[WALL]), &turned(0.0, [200.0, 0.0, 0.0]), &[0]);
    assert!(laid_there(&map, &turned(0.3, [200.0, 0.0, 0.0]), &placed, &flats).is_empty());
    // Deeper than the limit; and over a hole in the wall (four squares round it).
    let deep = squares(&[(0.0, 0.0, 0.3, 40.0 * UNIT, 2, 0)]);
    assert!(laid_there(&deep, &turned(0.0, [200.0, 0.0, 0.0]), &placed, &flats).is_empty());
    let holed = squares(&[(-3.0, 0.0, 2.0, 0.0, 99, 0), (3.0, 0.0, 2.0, 0.0, 99, 0), (0.0, 3.0, 2.0, 0.0, 99, 0), (0.0, -3.0, 2.0, 0.0, 99, 0)]);
    let (placed, flats) = one_room(&holed, &Transform::IDENTITY, &[0]);
    assert!(laid_there(&map, &Transform::IDENTITY, &placed, &flats).is_empty());
}

#[test]
fn two_sheets_of_one_model_laid_on_one_wall_never_tie() {
    let (placed, flats) = one_room(&squares(&[WALL]), &Transform::IDENTITY, &[0]);
    let pair = squares(&[(0.0, 0.0, 0.3, 2.0 * UNIT, 2, 0), (0.1, 0.0, 0.3, 6.0 * UNIT, 2, 0)]);
    let on = laid_there(&pair, &Transform::IDENTITY, &placed, &flats);
    assert_eq!(on.len(), 4, "both halves of both");
    let mut over: Vec<Order> = Vec::new();
    order_laid(&on.iter().map(|o| (o.patch.sheet as usize, *o)).collect::<Vec<_>>(), &mut over);
    let lift = |unit: usize| on.iter().find(|o| o.patch.sheet as usize == unit).unwrap().patch.lift.abs();
    assert_eq!(over.len(), 4, "each half of one over each of the other, and no order between two halves of one");
    assert!(over.iter().all(|o| lift(o.0) > lift(o.1) && o.2 == 1), "the deeper under the other, a step apart");
}

/// `m` with its square `n` a mark (its material a see-through picture) and that square's right side `slant` nearer.
fn marked(mut m: Mesh, n: usize, slant: f32) -> Mesh {
    m.materials = vec![engine::assets::Material::default(), engine::assets::Material { see_through: true, ..Default::default() }];
    m.parts[n].material = 1;
    for c in [n * 4 + 1, n * 4 + 3] {
        m.positions[c * 3 + 2] -= slant;
    }
    m
}

#[test]
fn a_mark_at_a_slant_is_drawn_over_the_wall_it_crosses_and_a_solid_face_is_not() {
    // Its left side a unit behind the wall, its right side a unit before it (1.1 degrees).
    let piece = (0.0, 0.0, 0.2, UNIT, 2, 0);
    let crossing = marked(squares(&[WALL, piece]), 1, 2.0 * UNIT);
    let d = drawn_each(&crossing);
    assert!(d[2..].iter().all(|&(lift, stack)| (lift - UNIT).abs() < 1e-5 && stack == 1), "{d:?}");
    let on: Vec<_> = flats_laid(&crossing).0.into_iter().flat_map(|f| f.laid).collect();
    assert!(!on.is_empty() && on.iter().all(|l| l.on == [0]), "it lies on the wall's group");
    let mut solid = crossing.clone();
    solid.parts[1].material = 0;
    assert_eq!(drawn_each(&solid)[2..], [(0.0, 0); 2]);
    // Half off the wall; more than a step of the order under it somewhere; of the wall's own layer.
    for piece in [(2.0, 0.0, 0.2, UNIT, 2, 0), (0.0, 0.0, 0.2, 9.0 * UNIT, 2, 0), (0.0, 0.0, 0.2, UNIT, 99, 0)] {
        assert_eq!(drawn_each(&marked(squares(&[WALL, piece]), 1, 2.0 * UNIT))[2..], [(0.0, 0); 2], "{piece:?}");
    }
    // Two marks on one wall, of two layers: the nearer layer's over the farther's.
    let two = marked(marked(squares(&[WALL, piece, (0.0, 0.0, 0.2, UNIT, 0, 0)]), 1, 2.0 * UNIT), 2, 2.0 * UNIT);
    let d = drawn_each(&two);
    assert!(d[4..].iter().zip(&d[2..4]).all(|(near, far)| near.0 >= far.0 && near.1 > far.1), "{d:?}");
}

#[test]
fn a_laid_face_names_the_faces_of_its_surface_over_it() {
    // A quad over the join of two of the wall's faces, a piece of paper and a mark at a slant: every half of the wall it lies
    // on named once, on its own first half, and each of its corners on one of them.
    let walls = [(-1.0, 0.0, 1.0, 0.0, 99, 0), (1.0, 0.0, 1.0, 0.0, 99, 0)];
    let paper = squares(&[walls[0], walls[1], (0.0, 0.0, 0.4, UNIT, 2, 0)]);
    for m in [marked(paper.clone(), 2, 2.0 * UNIT), paper] {
        let grounds: Vec<_> = flats_laid(&m).3.into_iter().filter(|r| r.first >= 12).map(|r| r.ground).collect();
        assert!(grounds.len() == 2 && grounds[1].is_empty(), "{grounds:?}");
        let mut on: Vec<usize> = grounds[0].iter().map(|g| g.0).collect();
        on.sort_unstable();
        assert_eq!(on, [3, 6], "the half of each it reaches");
        for corner in 0..4 {
            assert!(grounds[0].iter().any(|(_, w)| w[corner].iter().all(|&w| w > -1e-4)), "corner {corner}: {grounds:?}");
        }
    }
}

/// Each triangle's lift and stack, in `Mesh::indices`' order.
fn drawn_each(m: &Mesh) -> Vec<(f32, u8)> {
    let (flats, _, _, restacked) = flats_laid(m);
    let lift = |unit: u32| flats.iter().flat_map(|f| &f.patches).find(|p| p.sheet + 1 == unit).map_or(0.0, |p| p.lift.abs());
    (0..m.indices.len()).step_by(3).map(|first| restacked.iter().find(|r| r.first == first).map_or((0.0, 0), |r| (lift(r.unit), r.stack))).collect()
}

#[test]
fn a_models_mark_touching_a_rooms_wall_is_drawn_over_it_where_they_stand() {
    // A folded sheet of paper: one side on the wall, the other nine units before it.
    let mut sheet = marked(squares(&[(0.0, 0.0, 0.2, 0.0, 0, 0)]), 0, 9.0 * UNIT);
    sheet.materials[1].see_through = true;
    sheet.parts[0].material = 1;
    let (flats, sheet_of, _, restacked) = flats_laid(&sheet);
    let marks = resources::marks_of(&sheet, &flats, &sheet_of, &restacked);
    for (degrees, at) in [(0.0, [0.0; 3]), (31.0, [203.0, -2.0, -317.0])] {
        let there = turned(degrees, at);
        let (placed, room) = one_room(&squares(&[WALL]), &there, &[0]);
        let of: Vec<PlacedFlat> = flats.iter().map(|f| PlacedFlat::of(f, &there)).collect();
        let round = planes_round(&placed, &box_of(of.iter().map(|f| &f.bounds)));
        let on = marks_on(&marks, flats[0].side, &there, &placed, &round, |_, n| &room[n].surface);
        assert_eq!(on.len(), 1, "{degrees}");
        assert!((on[0].drawn - on[0].own).abs() < 2.0 * IN_PLANE && !on[0].over.is_empty());
        // The wall not in the picture: nothing to lie on.
        let hidden = Placed { shown: vec![vec![3]], ..placed };
        assert!(marks_on(&marks, flats[0].side, &there, &hidden, &round, |_, n| &room[n].surface).is_empty());
    }
}

/// Every mark the marks' rule draws over a surface it goes under, a line each (MARK: mesh, part, the face's first
/// place, lift, stack), what it adds to the loading, and that no two marks of one layer overlapping in one
/// plane are drawn by different amounts (the order of their stacks would be lost).
#[test]
#[ignore = "reads the prepared data (SH_RECORDS)"]
fn laid_marks_census() {
    let records = std::env::var("SH_RECORDS").expect("SH_RECORDS: the prepared data folder");
    let mut names: Vec<String> = std::fs::read_dir(std::path::Path::new(&records).join("meshes")).unwrap().filter_map(|e| e.ok()?.file_name().to_str()?.strip_suffix(".rec").map(str::to_string)).collect();
    names.sort();
    let (mut count, mut deepest, mut slowest, mut whole) = (0usize, 0.0f32, (0.0f64, String::new()), 0.0f64);
    for name in &names {
        let Ok(mesh) = engine::named::read_record::<Mesh>(&records, name) else { continue };
        // (The rule's own share: the least of three with the marks and with none.)
        let mut solid = mesh.clone();
        solid.materials.iter_mut().for_each(|m| m.see_through = false);
        let least = |m: &Mesh| {
            let once = |_| {
                let started = std::time::Instant::now();
                std::hint::black_box(flats_laid(m));
                started.elapsed().as_secs_f64()
            };
            (0..3).map(once).fold(f64::INFINITY, f64::min)
        };
        let took = least(&mesh) - least(&solid);
        whole += took;
        if took > slowest.0 {
            slowest = (took, name.clone());
        }
        let (flats, _, _, restacked) = flats_laid(&mesh);
        let lifts: std::collections::HashMap<u32, f32> = flats.iter().flat_map(|f| &f.patches).map(|p| (p.sheet + 1, p.lift)).collect();
        let at = |i: usize| -> [[f64; 3]; 3] { std::array::from_fn(|k| std::array::from_fn(|a| f64::from(mesh.positions[mesh.indices[i + k] as usize * 3 + a]))) };
        let part_of = |first: usize| mesh.parts.iter().position(|p| (p.first as usize..(p.first + p.count) as usize).contains(&first)).unwrap();
        let marks: Vec<_> = restacked.iter().filter(|r| lifts.get(&r.unit).is_some_and(|&l| l != 0.0) && mesh.materials.get(mesh.parts[part_of(r.first)].material as usize).is_some_and(|m| m.see_through)).collect();
        for (n, r) in marks.iter().enumerate() {
            let part = part_of(r.first);
            count += 1;
            deepest = deepest.max(lifts[&r.unit].abs());
            println!("MARK\t{name}\t{part}\t{}\t{:.5}\t{}", r.first, lifts[&r.unit].abs(), r.stack);
            for q in marks[n + 1..].iter().filter(|q| lifts[&q.unit] != lifts[&r.unit] && mesh.parts[part].behind == mesh.parts[part_of(q.first)].behind) {
                let (a, b) = (at(r.first), at(q.first));
                let Some((way, offset)) = super::plane_through(a[0].map(|v| v as f32), a[1].map(|v| v as f32), a[2].map(|v| v as f32)) else { continue };
                let w = way.map(f64::from);
                let flat = b.iter().all(|c| ((0..3).map(|k| w[k] * c[k]).sum::<f64>() - f64::from(offset)).abs() < f64::from(IN_PLANE));
                assert!(!(flat && triangles_overlap(w, &a, &b)), "{name}: two marks in one plane, laid by different amounts");
            }
        }
    }
    println!("{count} marks laid, deepest {deepest:.4} m; the rule adds {whole:.2} s over all meshes, at most {:.1} ms ({})", slowest.0 * 1e3, slowest.1);
}

/// Every mesh of the prepared data: how many faces the rule lays, how deep, and that where a laid face overlaps another
/// in the plane they are drawn in, the one the original files farther (its depth and its layer's steps) is under.
/// `SH_LAID_PLANES=PREFIX` lists the patches of the meshes so named.
#[test]
#[ignore = "reads the prepared data (SH_RECORDS)"]
fn laid_census() {
    let records = std::env::var("SH_RECORDS").expect("SH_RECORDS: the prepared data folder");
    let mut names: Vec<String> = std::fs::read_dir(std::path::Path::new(&records).join("meshes")).unwrap().filter_map(|e| e.ok()?.file_name().to_str()?.strip_suffix(".rec").map(str::to_string)).collect();
    names.sort();
    let (mut meshes, mut faces, mut patches, mut deepest, mut ties, mut wrong) = (0usize, 0usize, 0usize, 0.0f32, 0usize, 0usize);
    let (mut whole, mut over, mut most) = (0usize, 0usize, 0usize);
    let started = std::time::Instant::now();
    for name in &names {
        let Ok(mesh) = engine::named::read_record::<Mesh>(&records, name) else { continue };
        let (flats, _, _, restacked) = flats_laid(&mesh);
        if restacked.is_empty() {
            continue;
        }
        let units: std::collections::HashMap<u32, f32> = flats.iter().flat_map(|f| &f.patches).map(|p| (p.sheet + 1, p.lift)).collect();
        let own: std::collections::HashMap<usize, (f32, u8)> = restacked.iter().map(|r| (r.first, (units[&r.unit], r.stack))).collect();
        let laid = restacked.iter().filter(|r| units[&r.unit] != 0.0).count();
        meshes += 1;
        faces += laid;
        for r in restacked.iter().filter(|r| !r.ground.is_empty()) {
            (whole, over, most) = (whole + 1, over + r.ground.len(), most.max(r.ground.len()));
        }
        println!("{name}\tlaid {laid} faces\t{} stacked anew", restacked.len());
        for f in &flats {
            for p in f.patches.iter().filter(|p| p.lift != 0.0) {
                patches += 1;
                deepest = deepest.max(p.lift.abs());
                let on = f.laid.iter().find(|l| l.sheet == p.sheet).map(|l| l.on.clone()).unwrap_or_default();
                assert!(!on.is_empty(), "{name}: a laid patch on no face's group");
                if std::env::var("SH_LAID_PLANES").is_ok_and(|p| name.starts_with(&p)) {
                    println!("  {name} way {:?} offset {:.3} lift {:.4} box {:?} on {on:?}", f.normal.map(|v| (v * 100.0).round() / 100.0), f.offset, p.lift, p.bounds.map(|v| (v * 10.0).round() / 10.0));
                }
            }
        }
        // The faces where they are drawn: place, way, layer's place, lift, stack.
        let at = |i: u32| -> [f64; 3] { std::array::from_fn(|a| f64::from(mesh.positions[i as usize * 3 + a])) };
        let mut list: Vec<([[f64; 3]; 3], [f64; 3], u8, f64, u8)> = Vec::new();
        for part in &mesh.parts {
            for first in (part.first as usize..(part.first + part.count) as usize).step_by(3) {
                let t = &mesh.indices[first..first + 3];
                let p = [at(t[0]), at(t[1]), at(t[2])];
                let e = |k: usize| -> [f64; 3] { std::array::from_fn(|a| p[k][a] - p[0][a]) };
                let (u, v) = (e(1), e(2));
                let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                if l < 1e-12 {
                    continue;
                }
                let n = n.map(|c| c / l);
                let (lift, stack) = own.get(&first).copied().unwrap_or((0.0, mesh.stacks.get(t[0] as usize).copied().unwrap_or(0)));
                list.push((p.map(|q| std::array::from_fn(|a| q[a] + n[a] * f64::from(lift))), n, part.behind, f64::from(lift.abs()), stack));
            }
        }
        for (i, a) in list.iter().enumerate().filter(|(_, a)| a.3 > 0.0) {
            for (j, b) in list.iter().enumerate().filter(|(j, b)| *j != i && (b.3 == 0.0 || *j > i)) {
                let way: f64 = (0..3).map(|k| a.1[k] * b.1[k]).sum();
                let apart: f64 = (0..3).map(|k| b.1[k] * (a.0[0][k] - b.0[0][k])).sum();
                if way < f64::from(SAME_WAY) || apart.abs() > f64::from(IN_PLANE) || !triangles_overlap(a.1, &a.0, &b.0) {
                    continue;
                }
                let filed = |f: &([[f64; 3]; 3], [f64; 3], u8, f64, u8)| f64::from(f.2) * ORDER_STEP + f.3;
                if a.4 == b.4 {
                    ties += 1;
                    println!("TIE {name} {i} {j}: layers {} {} lifts {:.4} {:.4} stack {}", a.2, b.2, a.3, b.3, a.4);
                } else if (filed(a) - filed(b)).abs() > 1e-6 && (filed(a) > filed(b)) != (a.4 < b.4) {
                    wrong += 1;
                    println!("ORDER {name} {i} {j}: layers {} {} lifts {:.4} {:.4} stacks {} {}", a.2, b.2, a.3, b.3, a.4, b.4);
                }
            }
        }
    }
    println!("{over} faces of surfaces over {whole} laid faces, at most {most} over one");
    println!("{} meshes, {meshes} with laid faces: {faces} faces in {patches} patches, deepest {deepest:.4} m; {ties} ties, {wrong} against the original's order; {:.1} s", names.len(), started.elapsed().as_secs_f64());
    assert!(f64::from(deepest) < LAID_DEEPEST);
    assert_eq!((ties, wrong), (0, 0));
    assert_eq!((meshes, faces, patches), (CENSUS.0, CENSUS.1, CENSUS.2), "the disc's laid faces: another number means the rule or the data changed");
}

/// `laid_census`'s numbers over the disc (converter 81): meshes with laid faces, their laid faces, their patches.
const CENSUS: (usize, usize, usize) = (50, 540, 275);

/// What `laid_on` costs on the processor: every model of nine chunks round a place, all of them moving (nothing kept).
#[test]
#[ignore = "reads the prepared data (SH_RECORDS); a measure, run with nothing else running"]
fn laid_on_cost() {
    let data = std::path::PathBuf::from(std::env::var("SH_RECORDS").expect("SH_RECORDS: the prepared data folder"));
    for (tag, cx, cz) in [("THR", 0i32, -1i32), ("HP", 0, 3), ("RSR", -1, -1), ("SC", 0, 0)] {
        let (mut placed, mut meshes) = (Placed::default(), Vec::new());
        let mut models: Vec<(String, Vec<PlacedFlat>)> = Vec::new();
        for x in cx - 1..=cx + 1 {
            for z in cz - 1..=cz + 1 {
                let name = format!("{tag}{:02X}{:02X}", x as i8 as u8, z as i8 as u8);
                let Ok(mesh) = engine::named::read_record::<Mesh>(&data, &name) else { continue };
                let world = Transform { translation: [x as f32 * 40.0, 0.0, z as f32 * 40.0], ..Transform::IDENTITY };
                let flats = flats_laid(&mesh).0;
                let from = placed.flats.len();
                for (source, f) in flats.iter().enumerate() {
                    placed.flats.push((meshes.len(), 0, PlacedFlat { source, ..PlacedFlat::of(f, &world) }));
                }
                placed.boxes.push((box_of(placed.flats[from..].iter().map(|f| &f.2.bounds)), from..placed.flats.len()));
                placed.shown.push((0..64).collect());
                meshes.push(flats);
                for n in 0..40 {
                    let Ok(m) = engine::named::read_record::<Mesh>(&data, &format!("{name}.{n}")) else { continue };
                    models.push((format!("{name}.{n}"), flats_laid(&m).0.iter().map(|f| PlacedFlat::of(f, &world)).collect()));
                }
            }
        }
        let run = || -> (usize, Vec<String>) {
            let (mut patches, mut laid) = (0usize, Vec::new());
            for (name, planes) in &models {
                let round = planes_round(&placed, &box_of(planes.iter().map(|f| &f.bounds)));
                for f in planes {
                    for (p, b) in f.patches() {
                        patches += 1;
                        if let Some(o) = laid_on(f, p, &b.get(), &placed, &round, |r, n| &meshes[r][n].surface) {
                            laid.push(format!("{name} {:.4} m", o.patch.lift));
                        }
                    }
                }
            }
            (patches, laid)
        };
        run();
        let t = std::time::Instant::now();
        for _ in 0..20 {
            std::hint::black_box(run());
        }
        let took = t.elapsed().as_secs_f64() / 20.0;
        let (patches, laid) = run();
        println!("{tag}: {} rooms, {} planes, {} models of {patches} patches; {:.3} ms for all of them, {:.0} ns a model; laid: {laid:?}", meshes.len(), placed.flats.len(), models.len(), took * 1e3, took * 1e9 / models.len().max(1) as f64);
    }
}

/// The solid things with no material in the disc's rooms and models, beside faces that have one (`solid_with_no_picture`;
/// docs/notes/no-material.md): the drawbridge panel's levers alone.
#[test]
#[ignore = "reads the prepared data (SH_RECORDS)"]
fn solid_things_with_no_material() {
    let records = std::env::var("SH_RECORDS").expect("SH_RECORDS: the prepared data folder");
    let mut names: Vec<String> = std::fs::read_dir(std::path::Path::new(&records).join("meshes")).unwrap().filter_map(|e| e.ok()?.file_name().to_str()?.strip_suffix(".rec").map(str::to_string)).collect();
    names.sort();
    let mut found = Vec::new();
    for name in &names {
        let Ok(mesh) = engine::named::read_record::<Mesh>(&records, name) else { continue };
        if mesh.parts.iter().any(|p| mesh.materials.get(p.material as usize).is_some_and(|m| !m.picture.is_empty())) {
            found.extend(mesh.parts.iter().enumerate().filter(|(_, p)| resources::solid_with_no_picture(&mesh, p)).map(|(n, _)| format!("{name} {n}")));
        }
    }
    assert_eq!(found, ["THRFE08 19"]);
}

/// What the effects lying on the raised faces cost the processor in a picture (`Raised::seen_from`, `faces_under`): nine
/// chunks of the resort round its patch of earth (RSRFFFD part 129), a creature's 16 pools on it and 400 flakes round the
/// eye; and that only the raised faces are asked, a few beside the rooms' planes, and most effects none of them.
#[test]
#[ignore = "reads the prepared data (SH_RECORDS); a measure, run with nothing else running"]
fn effects_on_raised_cost() {
    let data = std::path::PathBuf::from(std::env::var("SH_RECORDS").expect("SH_RECORDS: the prepared data folder"));
    let (mut faces, mut planes, mut units) = (Vec::new(), 0usize, 0usize);
    for (x, z) in (-2..=0).flat_map(|x| (-4..=-2).map(move |z| (x, z))) {
        let Ok(mesh) = engine::named::read_record::<Mesh>(&data, &format!("RSR{:02X}{:02X}", x as i8 as u8, z as i8 as u8)) else { continue };
        let world = Transform { translation: [x as f32 * 40.0, 0.0, z as f32 * 40.0], ..Transform::IDENTITY };
        let (flats, _, count, _) = flats_laid(&mesh);
        planes += flats.len();
        for f in &flats {
            faces.extend(f.laid.iter().map(|l| Raised::of(l, &PlacedFlat::of(f, &world), &world, units + l.sheet as usize, 1000)));
        }
        units += count as usize;
    }
    let eye = [-6.4, -1.9, -93.0];
    let flat = |x: f32, y: f32, z: f32, half: f32| [[x - half, y, z + half], [x + half, y, z + half], [x - half, y, z - half], [x + half, y, z - half]];
    let pools: Vec<_> = (0..16).map(|n| flat(-6.7 + 0.1 * (n % 4) as f32, -0.1523, -95.5 + 0.35 * (n / 4) as f32, 0.05 + 0.02 * n as f32)).collect();
    let flakes = (0..400).map(|n| {
        let (x, y, z) = (-10.0 + (n % 20) as f32 * 0.4, -0.1 - (n % 13) as f32 * 0.25, -99.0 + (n / 20) as f32 * 0.35);
        [[x, y, z], [x + 0.02, y, z], [x, y + 0.02, z], [x + 0.02, y + 0.02, z]]
    });
    let all: Vec<[[f32; 3]; 4]> = pools.iter().copied().chain(flakes).collect();
    let picture = |of: &[[[f32; 3]; 4]]| -> (usize, Vec<usize>) {
        let raised: Vec<(Raised, [f32; 6])> = faces.iter().filter_map(|f| Some((*f, f.seen_from(eye)?))).collect();
        (raised.len(), of.iter().map(|c| faces_under(c, 0, &raised, eye).count()).collect())
    };
    let [with, without] = [&all[..], &all[16..]].map(|of| {
        let t = std::time::Instant::now();
        for _ in 0..2000 {
            std::hint::black_box(picture(of));
        }
        t.elapsed().as_secs_f64() / 2000.0 * 1e6
    });
    let (seen, on) = picture(&all);
    println!("{planes} planes, {} raised faces, {seen} seen from the eye; {} effects, 16 of them pools on the patch: {with:.1} microseconds a picture; without the pools {without:.1}", faces.len(), all.len());
    assert!(faces.len() * 20 < planes, "the raised faces are few beside the planes");
    assert!(on[..16].iter().all(|&n| n > 0) && on[16..].iter().all(|&n| n == 0), "the pools lie on the patch, the flakes on nothing: {on:?}");
}
