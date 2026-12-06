// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! A room's faces' texels at the disc's conversion (`face_texels`; the owner, Nov 22, of a lamp on the infirmary's
//! desk: "the light doesn't have shade below it or grounding below it"). The small things a room holds are the room's
//! own faces (a desk's lamp, a bottle, a jar, a cup on its saucer, plates), and at the rooms' 6 cm texel a lamp's foot,
//! a bottle's ring or a cup's contact is less than a texel: read between texels it smudges into a band, and a
//! bottle's sides come out a facet a texel. The still models' rule (objects.rs `texel_of`), for a room's own things:
//! - *a thing* is a room's faces that touch, a corner's place shared (a bottle, the lamp, the desk; the walls and the
//!   floor round them one large thing); its faces' texel is its largest side over 24, from 5 mm to the rooms' 6 cm;
//! - *a face as fine as the darkening a thing casts on it*: a thing rising in front of a face higher than the rays
//!   start (trace.wgsl `rays_from`: a centimetre) darkens it with nothing finer than the gap between them, so the face
//!   is charted at that gap, from the thing's own texel (where it touches: the desk's top under the bottle) to the
//!   rooms' 6 cm (a wall a hand's breadth behind it keeps the rooms').
//!
//! A room's picture is one layer of the atlas at most (laid whole while playing); a room whose faces would not fit has
//! every texel finer than the rooms' made a quarter coarser, again, until they fit (`Ground::bake_room`).

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use engine::scene::Transform;

use super::objects::{SMALLEST_TEXEL, START, TEXELS_ACROSS};
use super::{EMPTY, Face, Shapes, TEXEL, grow, length, moved, near_box, sub};

/// Two corners nearer than this (metres) are one place: their faces touch.
const TOUCH: f32 = 0.001;

/// Each face of room `s` placed at `world`, the texel it is charted at.
pub(crate) fn face_texels(s: &Shapes, world: &Transform) -> Vec<f32> {
    let n = s.faces.len();
    let corners_of = |f: &Face| -> Vec<[f32; 3]> { f.places[..if f.quad { 4 } else { 3 }].iter().map(|p| moved(world, *p)).collect() };
    let corners: Vec<Vec<[f32; 3]>> = s.faces.iter().map(corners_of).collect();
    // The faces that touch, one thing.
    let mut parent: Vec<usize> = (0..n).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut first: HashMap<[i32; 3], usize> = HashMap::new();
    for (i, c) in corners.iter().enumerate() {
        for p in c {
            match first.entry(p.map(|v| (v / TOUCH).round() as i32)) {
                Entry::Occupied(e) => {
                    let (a, b) = (root(&mut parent, *e.get()), root(&mut parent, i));
                    if a != b {
                        parent[a] = b;
                    }
                }
                Entry::Vacant(e) => {
                    e.insert(i);
                }
            }
        }
    }
    let thing: Vec<usize> = (0..n).map(|i| root(&mut parent, i)).collect();
    let mut things: HashMap<usize, (Vec<usize>, [f32; 6])> = HashMap::new();
    for (i, c) in corners.iter().enumerate() {
        let (faces, b) = things.entry(thing[i]).or_insert((Vec::new(), EMPTY));
        faces.push(i);
        for p in c {
            grow(b, *p);
        }
    }
    let boxes: Vec<[f32; 6]> = corners
        .iter()
        .map(|c| {
            let mut b = EMPTY;
            for p in c {
                grow(&mut b, *p);
            }
            b
        })
        .collect();
    // Each face's facing in the world, one long.
    let r = &world.rotation;
    let facings: Vec<[f32; 3]> = s
        .faces
        .iter()
        .map(|f| {
            let t: [f32; 3] = std::array::from_fn(|k| r[k][0] * f.facing[0] + r[k][1] * f.facing[1] + r[k][2] * f.facing[2]);
            let long = length(t).max(1e-9);
            t.map(|v| v / long)
        })
        .collect();
    let side = |b: &[f32; 6]| (0..3).map(|k| b[k + 3] - b[k]).fold(0.0f32, f32::max);
    let mut texels = vec![TEXEL; n];
    for (&t, (faces, b)) in &things {
        let texel = (side(b) / TEXELS_ACROSS).clamp(SMALLEST_TEXEL, TEXEL);
        for &i in faces {
            texels[i] = texels[i].min(texel);
        }
        if texel >= TEXEL {
            continue;
        }
        // The faces it darkens finer than the rooms' texel: within that of it, it rising in front of them higher than
        // the rays start; each at the gap between them.
        let points: Vec<[f32; 3]> = faces.iter().flat_map(|&i| corners[i].iter().copied()).collect();
        let tris: Vec<[[f32; 3]; 3]> = faces.iter().flat_map(|&i| halves(&corners[i])).collect();
        for j in 0..n {
            if texels[j] <= texel || thing[j] == t || !near_box(b, &boxes[j], TEXEL) {
                continue;
            }
            let (c, f) = (corners[j][0], facings[j]);
            if !points.iter().any(|p| {
                let d = sub(*p, c);
                d[0] * f[0] + d[1] * f[1] + d[2] * f[2] > START
            }) {
                continue;
            }
            let theirs = halves(&corners[j]);
            let gap = points
                .iter()
                .flat_map(|p| theirs.iter().map(move |t| apart(*p, t)))
                .chain(corners[j].iter().flat_map(|p| tris.iter().map(move |t| apart(*p, t))))
                .fold(f32::MAX, f32::min);
            texels[j] = texels[j].min(gap.clamp(texel, TEXEL));
        }
    }
    texels
}

/// A face's triangles (its corners in the world; a quad's two share their second and third corners).
fn halves(c: &[[f32; 3]]) -> Vec<[[f32; 3]; 3]> {
    if c.len() == 4 { vec![[c[0], c[1], c[2]], [c[2], c[1], c[3]]] } else { vec![[c[0], c[1], c[2]]] }
}

/// How far place `p` lies from triangle `t` (metres): from the nearest place within it, else on one of its edges.
fn apart(p: [f32; 3], t: &[[f32; 3]; 3]) -> f32 {
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let [a, b, c] = *t;
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (aa, cc, abc) = (dot(ab, ab), dot(ac, ac), dot(ab, ac));
    let det = aa * cc - abc * abc;
    if det > 1e-18 {
        let (d1, d2) = (dot(ab, ap), dot(ac, ap));
        let u = (cc * d1 - abc * d2) / det;
        let v = (aa * d2 - abc * d1) / det;
        if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
            return length(sub(ap, std::array::from_fn(|k| u * ab[k] + v * ac[k])));
        }
    }
    let edge = |x: [f32; 3], y: [f32; 3]| -> f32 {
        let e = sub(y, x);
        let l = dot(e, e);
        let s = if l > 1e-18 { (dot(sub(p, x), e) / l).clamp(0.0, 1.0) } else { 0.0 };
        length(sub(sub(p, x), e.map(|v| v * s)))
    };
    edge(a, b).min(edge(b, c)).min(edge(c, a))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3], facing: [f32; 3], at: u32) -> Face {
        Face { corners: [at, at + 1, at + 2, at + 3], part: 0, quad: true, places: [a, b, c, d], facing, normals: [facing; 4] }
    }

    /// A box `w` wide, `h` tall standing at (x, 0, z): its top and four sides.
    fn a_box(x: f32, z: f32, w: f32, h: f32, at: u32) -> Vec<Face> {
        let (x1, z1) = (x + w, z + w);
        vec![
            quad([x, h, z], [x1, h, z], [x, h, z1], [x1, h, z1], [0.0, 1.0, 0.0], at),
            quad([x, 0.0, z], [x1, 0.0, z], [x, h, z], [x1, h, z], [0.0, 0.0, -1.0], at + 4),
            quad([x, 0.0, z1], [x1, 0.0, z1], [x, h, z1], [x1, h, z1], [0.0, 0.0, 1.0], at + 8),
            quad([x, 0.0, z], [x, 0.0, z1], [x, h, z], [x, h, z1], [-1.0, 0.0, 0.0], at + 12),
            quad([x1, 0.0, z], [x1, 0.0, z1], [x1, h, z], [x1, h, z1], [1.0, 0.0, 0.0], at + 16),
        ]
    }

    /// A room of a floor 2 m wide, a bottle-sized box on it with a wall 3 cm behind it, a paper lying 2 mm over the
    /// floor and a desk-sized box far off: the bottle charted by its size, the floor under it as fine, the wall at the
    /// gap, the floor beyond the bottle's reach, the floor under the paper, and the desk at the rooms' texel.
    #[test]
    fn a_small_thing_and_the_faces_it_darkens_are_charted_by_its_size_and_the_gap() {
        let mut faces = vec![
            quad([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 0.0], 0),
            quad([1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [1.0, 0.0, 1.0], [2.0, 0.0, 1.0], [0.0, 1.0, 0.0], 4),
            quad([5.0, 0.0, 0.0], [6.0, 0.0, 0.0], [5.0, 0.0, 1.0], [6.0, 0.0, 1.0], [0.0, 1.0, 0.0], 8),
            // (The wall: 3 cm behind the bottle, a large thing of its own.)
            quad([0.0, 0.0, 0.37], [2.0, 0.0, 0.37], [0.0, 2.0, 0.37], [2.0, 2.0, 0.37], [0.0, 0.0, 1.0], 12),
            // (The paper.)
            quad([1.2, 0.002, 0.2], [1.5, 0.002, 0.2], [1.2, 0.002, 0.4], [1.5, 0.002, 0.4], [0.0, 1.0, 0.0], 16),
        ];
        faces.extend(a_box(0.4, 0.4, 0.08, 0.24, 20));
        faces.extend(a_box(5.0, 0.0, 1.5, 0.75, 40));
        let s = Shapes { faces, corners: 60, casting: Vec::new(), sides: Vec::new(), bounds: [0.0, 0.0, 0.0, 6.5, 2.0, 1.5] };
        let world = Transform { rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], translation: [0.0; 3] };
        let t = face_texels(&s, &world);
        assert!((t[5] - 0.01).abs() < 1e-6, "the bottle: {}", t[5]);
        assert_eq!(t[0], t[5], "the floor under it");
        assert!((t[3] - 0.03).abs() < 1e-4, "the wall 3 cm behind it: {}", t[3]);
        assert_eq!(t[1], TEXEL, "a floor face beyond its reach, under a paper lying lower than the rays start");
        assert!((t[4] - 0.3 / 24.0).abs() < 1e-6, "the paper, by its size: {}", t[4]);
        assert_eq!(t[2], TEXEL, "the floor far off");
        assert_eq!(t[10], TEXEL, "the desk");
    }

    /// A place's distance from a triangle: over it, beside an edge, beyond a corner.
    #[test]
    fn apart_is_the_nearest_distance() {
        let t = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        assert!((apart([0.2, 0.5, 0.2], &t) - 0.5).abs() < 1e-6);
        assert!((apart([0.5, 0.0, -0.3], &t) - 0.3).abs() < 1e-6);
        assert!((apart([-0.3, 0.0, -0.4], &t) - 0.5).abs() < 1e-6);
    }
}
