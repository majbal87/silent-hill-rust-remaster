// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Cybil's torn back as the owner designed it in SH Studio (its Characters page, Cybil possessed:
//! ~/projects/sh-studio port/studio/src/cybil_page.rs, the same rules here on our own records): her shirt torn on her
//! back, her skin showing, and where the parasite comes out of it, the wound; after she is saved, the creature gone,
//! the tear and a little blood on her skin.
//!
//! The torn back is a picture made from her own: each face of her chest part that faces back (her shirt's colour row
//! 2, or row 10 where the game paints the parasite as a red patch, its centre behind her chest bone) gets its own place
//! in it at twice her picture's texels, its shirt her own shirt's colours (row 2; the patch's red filled from the
//! nearest shirt texel), and where the tear is, the tear's frayed edge, her skin (her forearm's colour) and the wound.
//! Her chest part's mesh is made again with those faces on the new picture; nothing else of her changes.
//!
//! The creature sits in her skin (his word, Nov 15: "more natural and smaller, sitting in her exposed skin"): the wound
//! follows the creature's own outline where it crosses her skin, on average through its writhing, and possessed, a lip
//! of her skin rises round it (triangles on her chest bone in her chest part's mesh, raw against the creature, swollen,
//! then her skin as painted round it; their texels a band of the torn back's picture).
//!
//! Her back's form as she bends (his word, Nov 28: "just a rounder back"): the game hangs the corners of her back by
//! her armholes on her arms' bones (and those at her waist on her waist's), and her back's faces reach from them
//! straight to her spine; lying on her front with her arms past her head, her back folded along her spine like a roof.
//! In the made mesh each such edge, one corner on her chest bone and one on another bone, gets a corner of its own on
//! her chest bone, placed and facing as her standing pose has it there, and the faces either side of the edge are cut
//! at it: her back keeps its own round form on her chest bone, and only the strip by the joint bends with the arm.
//! Standing, every new corner lies on its face, so her shape and her back's picture are as before.
//!
//! Fixed numbers, who decided them: the joint's strip (the last quarter of each such edge) is the Remaster's (Nov 28),
//! for his rounder back. Every other number here is the owner's design tool's (SH Studio's page, which he
//! designed it with): the tear's shape and noise, the wound's, lip's and blood's colours, the wound's outline (24 ways
//! round, 2 mm round the creature), the lip's rings and band, the creature's thickness (0.20 m), the picture's density
//! (2) and width (256). Its place on her chest bone (x 0, y -20, z -22) is the Remaster's earlier
//! place, his values counted from it. The rows (2 her shirt, 10 the patch) and her parts are the game's.

use engine::assets::{Material, Mesh, MeshPart, Picture};

use super::CHEST;

/// A point or a direction (metres, the game's axes: y down).
pub type V3 = [f32; 3];

/// The owner's design: how deep the creature sits in her skin (% of its thickness, 0 all out), how torn her shirt is
/// round it (%), its place (cm higher and to her left of the Remaster's place), its angle (degrees its head leans out of
/// her back), its turn (degrees toward her left shoulder) and its size (% of the game's).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Design {
    pub depth: f32,
    pub torn: f32,
    pub up: f32,
    pub across: f32,
    pub angle: f32,
    pub turn: f32,
    pub size: f32,
}

/// His design (SH Studio's cybil.txt, Nov 15), made smaller and fitted into her skin as he asked the same day: a third
/// of the game's size, half of it in her skin, lying along her back between her shoulder blades.
pub const SAVED: Design = Design { depth: 48.0, torn: 14.0, up: 4.0, across: 1.0, angle: 6.0, turn: 0.0, size: 34.0 };

/// Each value's key (the settings' `cybil.<key>`, SH Studio's cybil.txt `<key>`) and its range there.
pub const KEYS: [(&str, f32, f32); 7] =
    [("depth", 0.0, 95.0), ("torn", 0.0, 100.0), ("up", -20.0, 15.0), ("across", -12.0, 12.0), ("angle", -20.0, 70.0), ("turn", -60.0, 60.0), ("size", 20.0, 130.0)];

impl Design {
    fn get_mut(&mut self, k: usize) -> &mut f32 {
        match k {
            0 => &mut self.depth,
            1 => &mut self.torn,
            2 => &mut self.up,
            3 => &mut self.across,
            4 => &mut self.angle,
            5 => &mut self.turn,
            _ => &mut self.size,
        }
    }

    /// The design from the settings (`cybil.depth` and so on, read as SH Studio reads its file: a `%`, `°` or `cm`
    /// after the number is let be), each in its range; a key not there, or not a number, keeps his saved value.
    pub fn from_settings(get: impl Fn(&str) -> Option<String>) -> Design {
        let mut d = SAVED;
        for (k, &(key, lo, hi)) in KEYS.iter().enumerate() {
            let Some(text) = get(&format!("cybil.{key}")) else { continue };
            let x = text.trim().trim_end_matches(['%', '°']).trim_end_matches("cm").trim();
            match x.parse::<f32>() {
                Ok(x) if x.is_finite() => *d.get_mut(k) = x.clamp(lo, hi),
                _ => eprintln!("[settings] cybil.{key}={text}: a number from {lo} to {hi}: {} kept", *d.get_mut(k)),
            }
        }
        d
    }
}

// ------------------------------------------------------------------------------------------------- frames

/// A turn and a place (rows times a point, then the place; metres), as the game keeps its matrices.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub m: [[f32; 3]; 3],
    pub t: V3,
}

impl Frame {
    pub const ID: Frame = Frame { m: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], t: [0.0; 3] };

    /// The game's matrix (rotation 4.12, place 1/256 metre).
    pub fn of(t: &crate::maths::Transform) -> Frame {
        Frame { m: t.rotation.map(|r| r.map(|v| v as f32 / 4096.0)), t: t.translation.map(|v| v as f32 / 256.0) }
    }

    /// Back to the game's matrix, rounded.
    pub fn game(&self) -> crate::maths::Transform {
        crate::maths::Transform { rotation: self.m.map(|r| r.map(|v| (v * 4096.0).round() as i32)), translation: self.t.map(|v| (v * 256.0).round() as i32) }
    }

    pub fn rotate(&self, v: V3) -> V3 {
        let m = self.m;
        [0, 1, 2].map(|r| m[r][0] * v[0] + m[r][1] * v[1] + m[r][2] * v[2])
    }

    pub fn apply(&self, v: V3) -> V3 {
        let r = self.rotate(v);
        [r[0] + self.t[0], r[1] + self.t[1], r[2] + self.t[2]]
    }

    /// This system's, then `local`'s in it.
    pub fn then(&self, local: &Frame) -> Frame {
        let m = std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| self.m[r][k] * local.m[k][c]).sum()));
        Frame { m, t: self.apply(local.t) }
    }

    /// A point of the world in this system (its rotation a turn: the transpose undoes it).
    pub fn back(&self, p: V3) -> V3 {
        let d = [p[0] - self.t[0], p[1] - self.t[1], p[2] - self.t[2]];
        let m = self.m;
        [0, 1, 2].map(|c| m[0][c] * d[0] + m[1][c] * d[1] + m[2][c] * d[2])
    }
}

/// The Remaster's place for the creature's root on her chest bone: x 0, y -20, z -22 (1/256 metre).
pub const BASE_AT: V3 = [0.0, -20.0 / 256.0, -22.0 / 256.0];
/// The creature's thickness from its belly (metres at the game's size): how far in its depth goes.
const THICK: f32 = 0.20;

/// The creature's root on her chest bone for the design `d`: its head up her back, its belly into it, turned toward
/// her left, leaning out, scaled by its size, and sunk into her skin by its depth.
pub fn creature_frame(d: &Design) -> Frame {
    // Its +z (head) up her back (her -y), its +y (belly) into her back (her +z), its x hers.
    let base = Frame { m: [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]], t: [0.0; 3] };
    let (st, ct) = d.turn.to_radians().sin_cos();
    let turn = Frame { m: [[ct, -st, 0.0], [st, ct, 0.0], [0.0, 0.0, 1.0]], t: [0.0; 3] };
    let (sa, ca) = d.angle.to_radians().sin_cos();
    let lean = Frame { m: [[1.0, 0.0, 0.0], [0.0, ca, -sa], [0.0, sa, ca]], t: [0.0; 3] };
    let mut f = turn.then(&lean).then(&base);
    let k = d.size / 100.0;
    for row in &mut f.m {
        for x in row {
            *x *= k;
        }
    }
    f.t = [BASE_AT[0] - d.across / 100.0, BASE_AT[1] - d.up / 100.0, BASE_AT[2] + d.depth / 100.0 * THICK * k];
    f
}

// ------------------------------------------------------------------------------------------------- the torn back

/// What is drawn: the creature coming out of her torn back, or (saved) the creature gone, the tear and the blood.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Possessed,
    Saved,
}

/// Her shirt's colour row and the patch's (the game paints the parasite with row 10 over the shirt's texels).
pub const SHIRT_ROW: u32 = 2;
pub const PATCH_ROW: u32 = 10;

/// The torn back's picture: twice her picture's texels, 256 wide.
const DENSITY: f32 = 2.0;
/// How far along an edge from her chest bone's corner to another bone's her back's new corner goes: the last quarter by
/// the joint bends.
const JOINT_SHARE: f32 = 0.75;
const ATLAS_W: u32 = 256;

/// The lip of her skin round the creature where it comes out of her (possessed): RIM_SEGMENTS round it; its texels a
/// band of the torn back's picture below her back's faces, RIM_COLUMNS a segment and RIM_ROWS across it.
const RIM_SEGMENTS: usize = 32;
const RIM_COLUMNS: u32 = 4;
const RIM_ROWS: u32 = 12;
/// The lip's rings from inside out: how far out from where it meets the creature (in lip widths; below 0 under the
/// creature) and how high it stands out of her skin (in lip heights; below 0 under her skin, so it rises out of it).
const RIM_RINGS: [(f32, f32); 4] = [(-0.45, 0.45), (0.0, 1.0), (0.5, 0.55), (1.0, -0.3)];

/// The wound's outline: how far it reaches from its middle, WOUND_BINS ways round, and how far round the creature's
/// own outline at her skin (metres).
const WOUND_BINS: usize = 24;
const WOUND_MARGIN: f32 = 0.002;

/// Where the creature comes out of her skin (her chest bone's x and y): its middle, its head's way on her back, the
/// half length (along it) and half width round it, and its outline (how far it reaches each way round, from the head's
/// way toward her left).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wound {
    root: [f32; 2],
    along: [f32; 2],
    half: [f32; 2],
    reach: [f32; WOUND_BINS],
}

impl Wound {
    /// Where it is when the creature nowhere meets her: at its place for the design `d`, small.
    pub fn fallback(d: &Design) -> Wound {
        Wound { root: [BASE_AT[0] - d.across / 100.0, BASE_AT[1] - d.up / 100.0], along: [0.0, -1.0], half: [0.02, 0.015], reach: [0.015; WOUND_BINS] }
    }

    /// A wound round where the creature crosses her skin through its writhing (`points`: for each of its keyframes,
    /// where its edges cross her skin), its head's way `along`: its middle round them all, its outline each way round
    /// the farthest of a keyframe's that way (the ways none lies taken from their neighbours, smoothed), on average over
    /// the keyframes, and its half sizes its outline's farthest along it and across it.
    fn round(points: &[Vec<[f32; 2]>], along: [f32; 2]) -> Wound {
        let all: Vec<[f32; 2]> = points.iter().flatten().copied().collect();
        let n = all.len().max(1) as f32;
        let root = [all.iter().map(|p| p[0]).sum::<f32>() / n, all.iter().map(|p| p[1]).sum::<f32>() / n];
        let mut w = Wound { root, along, half: [0.0; 2], reach: [0.0; WOUND_BINS] };
        let keys: Vec<&Vec<[f32; 2]>> = points.iter().filter(|k| !k.is_empty()).collect();
        for key in &keys {
            let mut far = [f32::NAN; WOUND_BINS];
            for p in key.iter() {
                let (u, v) = w.uw(*p);
                let b = bin(v.atan2(u));
                let r = (u * u + v * v).sqrt();
                far[b] = if far[b].is_nan() { r } else { far[b].max(r) };
            }
            for b in 0..WOUND_BINS {
                let r = if far[b].is_nan() {
                    // The nearest ways with a point, each side, weighed by how near.
                    let side = |step: isize| (1..WOUND_BINS as isize).map(|k| (k, far[(b as isize + step * k).rem_euclid(WOUND_BINS as isize) as usize])).find(|(_, r)| !r.is_nan());
                    match (side(1), side(-1)) {
                        (Some((ka, a)), Some((kb, c))) => (a * kb as f32 + c * ka as f32) / (ka + kb) as f32,
                        _ => 0.015,
                    }
                } else {
                    far[b]
                };
                w.reach[b] += r / keys.len() as f32;
            }
        }
        for _ in 0..2 {
            let r = w.reach;
            for b in 0..WOUND_BINS {
                w.reach[b] = 0.25 * r[(b + WOUND_BINS - 1) % WOUND_BINS] + 0.5 * r[b] + 0.25 * r[(b + 1) % WOUND_BINS];
            }
        }
        w.reach = w.reach.map(|r| r + WOUND_MARGIN);
        for (b, r) in w.reach.iter().enumerate() {
            let a = std::f32::consts::TAU * b as f32 / WOUND_BINS as f32;
            w.half = [w.half[0].max((r * a.cos()).abs()), w.half[1].max((r * a.sin()).abs())];
        }
        w.half = w.half.map(|h| h + 0.006);
        w
    }

    /// A point's place along it and across it.
    fn uw(&self, p: [f32; 2]) -> (f32, f32) {
        let d = [p[0] - self.root[0], p[1] - self.root[1]];
        (d[0] * self.along[0] + d[1] * self.along[1], d[0] * self.along[1] - d[1] * self.along[0])
    }

    /// The point `u` along it and `w` across it (her chest bone's x and y).
    fn at(&self, u: f32, w: f32) -> [f32; 2] {
        [self.root[0] + u * self.along[0] + w * self.along[1], self.root[1] + u * self.along[1] - w * self.along[0]]
    }

    /// How far its edge reaches the way `a` (radians from its head's way toward her left), a little ragged.
    fn edge(&self, a: f32) -> f32 {
        let x = (a / std::f32::consts::TAU).rem_euclid(1.0) * WOUND_BINS as f32;
        let (i, k) = (x.floor() as usize % WOUND_BINS, x.fract());
        (self.reach[i] * (1.0 - k) + self.reach[(i + 1) % WOUND_BINS] * k) * (1.0 + 0.5 * (ragged(a, 4.2) - 1.0))
    }

    /// The lip's width and height round it (metres): as the creature is wide where it comes out.
    fn lip(&self) -> (f32, f32) {
        let r = self.reach.iter().sum::<f32>() / WOUND_BINS as f32;
        ((0.4 * r).clamp(0.005, 0.02), (0.16 * r).clamp(0.002, 0.007))
    }

    /// A point of the lip's ring `out` lip widths out from where it meets the creature, the way `a` round it.
    fn ring(&self, a: f32, out: f32) -> [f32; 2] {
        let r = self.edge(a) + out * self.lip().0;
        self.at(r * a.cos(), r * a.sin())
    }

    /// The tear round it for `torn` (percent): its half length and half width.
    fn tear(&self, torn: f32) -> (f32, f32) {
        let t = torn / 100.0;
        (self.half[0] * 1.1 + 0.015 + 0.2 * t, self.half[1] * 1.25 + 0.012 + 0.1 * t)
    }
}

/// The bin of the way `a` round the wound.
fn bin(a: f32) -> usize {
    ((a / std::f32::consts::TAU).rem_euclid(1.0) * WOUND_BINS as f32).round() as usize % WOUND_BINS
}

/// Where triangles `tris` (her chest bone's space) cross her skin, `out_of` saying how far a point is out of it: the
/// points where their edges cross it, or (all of them out) where they lie within a centimetre and a half of it.
fn crossings(tris: &[V3], out_of: &impl Fn(V3) -> f32) -> Vec<[f32; 2]> {
    let mut points = Vec::new();
    for t in tris.chunks(3) {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let (fa, fb) = (out_of(a), out_of(b));
            if (fa > 0.0) != (fb > 0.0) {
                let s = fa / (fa - fb);
                points.push([a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s]);
            }
        }
    }
    if points.is_empty() {
        points = tris.iter().filter(|p| out_of(**p).abs() < 0.015).map(|p| [p[0], p[1]]).collect();
    }
    points
}

/// A face of her back: its triangle in her chest mesh, its corners on her chest bone, its texels in her picture, its
/// place in the torn back's picture (the corners' texels there, and its cell).
#[derive(Clone, Debug)]
struct BackFace {
    triangle: usize,
    local: [V3; 3],
    src: [[f32; 2]; 3],
    at: [[f32; 2]; 3],
    cell: [u32; 4],
}

/// A corner of the lip: its place on her chest bone, its texel in the torn back's picture, and the back face it rises
/// from (whose light it takes).
#[derive(Clone, Copy, Debug)]
pub struct RimCorner {
    local: V3,
    at: [f32; 2],
    face: usize,
}

/// Her back's faces laid out in the torn back's picture and below them the lip's band, and her shirt's texels (row 2,
/// the patch's red filled).
pub struct Back {
    faces: Vec<BackFace>,
    /// Every corner of her chest part on her chest bone, and its normal there (her standing pose).
    local: Vec<V3>,
    facing: Vec<V3>,
    w: u32,
    h: u32,
    rim_at: [u32; 2],
    tw: u32,
    th: u32,
    shirt: Vec<[u8; 4]>,
}

fn hash(x: i32, y: i32, s: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ s.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0xFFFF) as f32 / 65535.0
}

/// A ragged edge: how far out the tear reaches at the angle `a` (1 its ellipse), its own for each seed.
fn ragged(a: f32, seed: f32) -> f32 {
    1.0 + 0.08 * (3.0 * a + seed).sin() + 0.06 * (7.0 * a + 2.1 * seed).sin() + 0.05 * (13.0 * a + 0.7 * seed).sin() + 0.03 * (23.0 * a + 3.3 * seed).sin()
}

/// The triangles of `mesh` in its parts' order: (triangle number, its part, its three corners).
fn triangles(mesh: &Mesh) -> impl Iterator<Item = (usize, usize, [usize; 3])> + '_ {
    mesh.parts.iter().enumerate().flat_map(move |(p, part)| {
        (part.first / 3..(part.first + part.count) / 3).map(move |t| {
            let i = 3 * t as usize;
            (t as usize, p, [0, 1, 2].map(|k| mesh.indices[i + k] as usize))
        })
    })
}

/// Texel (x, y) of layer `layer` of `p`.
fn texel(p: &Picture, layer: u32, x: u32, y: u32) -> [u8; 4] {
    let i = (((layer * p.height + y) * p.width + x) * 4) as usize;
    p.texels.get(i..i + 4).map_or([0; 4], |t| [t[0], t[1], t[2], t[3]])
}

/// How many times her back was built on this thread (the tests count the builds).
#[cfg(test)]
thread_local! {
    pub static BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Back {
    /// Her back from her chest part's mesh `chest`, each corner's place on her chest bone `local` (metres) and its
    /// normal there `facing`, and her picture `picture`.
    pub fn new(chest: &Mesh, local: &[V3], facing: &[V3], picture: &Picture) -> Back {
        #[cfg(test)]
        BUILDS.with(|b| b.set(b.get() + 1));
        let mut faces = Vec::new();
        let (mut x, mut y, mut row_h) = (0u32, 0u32, 0u32);
        for (triangle, part, c) in triangles(chest) {
            let layer = chest.materials.get(chest.parts[part].material as usize).map_or(u32::MAX, |m| m.layer);
            if !(layer == SHIRT_ROW || layer == PATCH_ROW) {
                continue;
            }
            let local = c.map(|k| local[k]);
            // Behind her chest bone: her back (the game's normals here point the other way, so the place decides).
            let centre = [0, 1, 2].map(|a| (local[0][a] + local[1][a] + local[2][a]) / 3.0);
            if centre[2] > -0.02 {
                continue;
            }
            let src = c.map(|k| [chest.places[2 * k], chest.places[2 * k + 1]]);
            let lo = [0, 1].map(|a| src.iter().map(|s| s[a]).fold(f32::MAX, f32::min));
            let hi = [0, 1].map(|a| src.iter().map(|s| s[a]).fold(f32::MIN, f32::max));
            let (cw, ch) = (((hi[0] - lo[0]) * DENSITY).ceil() as u32 + 3, ((hi[1] - lo[1]) * DENSITY).ceil() as u32 + 3);
            if x + cw > ATLAS_W {
                x = 0;
                y += row_h;
                row_h = 0;
            }
            let at = src.map(|s| [x as f32 + 1.5 + (s[0] - lo[0]) * DENSITY, y as f32 + 1.5 + (s[1] - lo[1]) * DENSITY]);
            faces.push(BackFace { triangle, local, src, at, cell: [x, y, cw, ch] });
            x += cw;
            row_h = row_h.max(ch);
        }
        let rim_at = [0, y + row_h + 1];
        Back { faces, local: local.to_vec(), facing: facing.to_vec(), w: ATLAS_W, h: (rim_at[1] + RIM_ROWS + 1).next_power_of_two().max(16), rim_at, tw: picture.width, th: picture.height, shirt: clean_shirt(picture) }
    }

    /// How many faces of her back there are.
    #[cfg(test)]
    pub fn faces(&self) -> usize {
        self.faces.len()
    }

    /// The back face under (x, y) seen from behind her (her chest bone's space): its number and its depth there, the
    /// outermost where two are.
    fn hit(&self, x: f32, y: f32) -> Option<(usize, f32)> {
        let mut best: Option<(usize, f32)> = None;
        for (k, f) in self.faces.iter().enumerate() {
            let Some(b) = inside(&f.local.map(|p| [p[0], p[1]]), [x, y]) else { continue };
            let z = b[0] * f.local[0][2] + b[1] * f.local[1][2] + b[2] * f.local[2][2];
            if best.is_none_or(|(_, bz)| z < bz) {
                best = Some((k, z));
            }
        }
        best
    }

    /// The back face whose middle is nearest (x, y), and its middle's depth.
    fn nearest(&self, x: f32, y: f32) -> (usize, f32) {
        let mut best = (f32::MAX, 0, -0.075);
        for (k, f) in self.faces.iter().enumerate() {
            let c = [0, 1, 2].map(|a| (f.local[0][a] + f.local[1][a] + f.local[2][a]) / 3.0);
            let d = (c[0] - x).powi(2) + (c[1] - y).powi(2);
            if d < best.0 {
                best = (d, k, c[2]);
            }
        }
        (best.1, best.2)
    }

    /// Her skin's depth on her back at (x, y) (her chest bone's space).
    fn skin_z(&self, x: f32, y: f32) -> f32 {
        self.hit(x, y).unwrap_or_else(|| self.nearest(x, y)).1
    }

    /// Where the creature meets her skin through its writhing (`creature`: its triangles at each of its keyframes, three
    /// corners a triangle, on her chest bone), its head's way `head` on her back. None: it nowhere meets her.
    pub fn wound(&self, creature: &[Vec<V3>], head: V3) -> Option<Wound> {
        let l = (head[0] * head[0] + head[1] * head[1]).sqrt().max(1e-4);
        let along = [head[0] / l, head[1] / l];
        let out_of = |p: V3| self.skin_z(p[0], p[1]) - p[2];
        let points: Vec<Vec<[f32; 2]>> = creature.iter().map(|k| crossings(k, &out_of)).collect();
        if points.iter().all(|k| k.is_empty()) {
            return None;
        }
        Some(Wound::round(&points, along))
    }

    /// The torn back's picture for the design `d` and the look `look`: the tear round the wound `wound`, her skin's
    /// colour `skin` and, possessed, the lip's band.
    pub fn picture(&self, wound: &Wound, skin: [f32; 3], d: &Design, look: Look) -> Picture {
        let mut px = vec![0u8; (self.w * self.h * 4) as usize];
        let (tw, th) = (self.tw as i32, self.th as i32);
        let tear = wound.tear(d.torn);
        let mut put = |i: u32, j: u32, c: [u8; 4]| {
            let at = ((j * self.w + i) * 4) as usize;
            px[at..at + 4].copy_from_slice(&c);
        };
        for face in &self.faces {
            let [cx, cy, cw, ch] = face.cell;
            for j in cy..cy + ch {
                for i in cx..cx + cw {
                    let p = [i as f32 + 0.5, j as f32 + 0.5];
                    let b = bary(&face.at, p);
                    let s = [0, 1].map(|a| b[0] * face.src[0][a] + b[1] * face.src[1][a] + b[2] * face.src[2][a]);
                    let q = [0, 1, 2].map(|a| b[0] * face.local[0][a] + b[1] * face.local[1][a] + b[2] * face.local[2][a]);
                    let (sx, sy) = ((s[0].floor() as i32).clamp(0, tw - 1), (s[1].floor() as i32).clamp(0, th - 1));
                    let shirt = self.shirt[(sy * tw + sx) as usize];
                    put(i, j, torn_texel(shirt, skin, q, wound, tear, look, (i as i32, j as i32)));
                }
            }
        }
        if look == Look::Possessed {
            // The lip's band: raw against the creature, swollen, then her skin as it is painted round it.
            let n = RIM_SEGMENTS as u32 * RIM_COLUMNS;
            let painted_skin = rgb8(skin);
            for j in 0..RIM_ROWS {
                let out = rim_out(j as f32);
                for i in 0..n {
                    let p = wound.ring(std::f32::consts::TAU * i as f32 / (n - 1) as f32, out);
                    let q = [p[0], p[1], self.skin_z(p[0], p[1])];
                    let (x, y) = (self.rim_at[0] + i, self.rim_at[1] + j);
                    let painted = torn_texel(painted_skin, skin, q, wound, tear, look, (x as i32, y as i32));
                    put(x, y, lip_texel(out, painted, skin, hash(x as i32, y as i32, 7), hash(x as i32 / 2, 0, 13)));
                }
            }
        }
        Picture { width: self.w, height: self.h, layers: 1, texels: px }
    }

    /// The lip round the wound `wound` (possessed), three corners a triangle.
    pub fn rim(&self, wound: &Wound) -> Vec<RimCorner> {
        let height = wound.lip().1;
        let n = (RIM_SEGMENTS as u32 * RIM_COLUMNS) as f32;
        let (o0, o1) = (RIM_RINGS[0].0, RIM_RINGS[RIM_RINGS.len() - 1].0);
        let corner = |k: usize, r: usize| {
            let (out, up) = RIM_RINGS[r];
            let p = wound.ring(std::f32::consts::TAU * k as f32 / RIM_SEGMENTS as f32, out);
            let (face, z) = self.hit(p[0], p[1]).unwrap_or_else(|| self.nearest(p[0], p[1]));
            let at = [self.rim_at[0] as f32 + 0.5 + k as f32 / RIM_SEGMENTS as f32 * (n - 1.0), self.rim_at[1] as f32 + 0.5 + (out - o0) / (o1 - o0) * (RIM_ROWS - 1) as f32];
            RimCorner { local: [p[0], p[1], z - up * height], at, face }
        };
        let mut out = Vec::new();
        for k in 0..RIM_SEGMENTS {
            for r in 0..RIM_RINGS.len() - 1 {
                let (a, b, c, d) = (corner(k, r), corner(k + 1, r), corner(k + 1, r + 1), corner(k, r + 1));
                out.extend([a, b, c, a, c, d]);
            }
        }
        out
    }

    /// Her chest part's mesh `chest` with her back's faces on the torn back's picture `picture` (its texels at their
    /// places there, each in a material of its own beside its own one's), every other face as it was, the faces either
    /// side of her back's edges to another bone cut at a corner of their own on her chest bone, and the lip `rim` on
    /// her chest bone (in the material of her back's first, each corner lit as the back face it rises from).
    pub fn mesh(&self, chest: &Mesh, picture: &str, rim: &[RimCorner]) -> Mesh {
        let mut m = chest.clone();
        let back: std::collections::HashMap<usize, &BackFace> = self.faces.iter().map(|f| (f.triangle, f)).collect();
        let mut joints = std::collections::HashSet::new();
        for f in &self.faces {
            let c = triangles(chest).find(|t| t.0 == f.triangle).map_or([0; 3], |t| t.2);
            for i in 0..3 {
                let (a, b) = (c[i], c[(i + 1) % 3]);
                if on_chest_bone(chest, a) != on_chest_bone(chest, b) {
                    joints.insert(edge(chest, a, b));
                }
            }
        }
        let cut = |a: usize, b: usize| joints.contains(&edge(chest, a, b));
        let mut indices = Vec::with_capacity(chest.indices.len());
        let mut parts = Vec::new();
        let mut moved: Vec<(usize, &BackFace)> = Vec::new();
        for (p, part) in chest.parts.iter().enumerate() {
            let first = indices.len() as u32;
            for (triangle, tp, c) in triangles(chest) {
                if tp != p {
                    continue;
                }
                match back.get(&triangle) {
                    Some(f) => moved.push((p, f)),
                    None => {
                        let places = c.map(|k| [chest.places[2 * k], chest.places[2 * k + 1]]);
                        for (i, j) in pieces(c, &cut).into_iter().flatten() {
                            let k = if i == j { c[i] as u32 } else { self.joint_corner(&mut m, chest, c[i], c[j], places[i], places[j]) };
                            indices.push(k);
                        }
                    }
                }
            }
            if indices.len() as u32 > first {
                parts.push(MeshPart { first, count: indices.len() as u32 - first, ..*part });
            }
        }
        // A material on the torn back for each part's own (its blend and marks kept).
        let mut lip_part = None;
        for (p, part) in chest.parts.iter().enumerate() {
            let faces: Vec<&BackFace> = moved.iter().filter(|(mp, _)| *mp == p).map(|(_, f)| *f).collect();
            if faces.is_empty() {
                continue;
            }
            let own = chest.materials.get(part.material as usize).cloned().unwrap_or_default();
            let material = m.materials.len() as u32;
            m.materials.push(Material { picture: picture.to_string(), layer: 0, ..own });
            let first = indices.len() as u32;
            for f in faces {
                let c = triangles(chest).find(|t| t.0 == f.triangle).map_or([0; 3], |t| t.2);
                for (i, j) in pieces(c, &cut).into_iter().flatten() {
                    if i == j {
                        indices.push((m.positions.len() / 3) as u32);
                        copy_corner(&mut m, chest, c[i], f.at[i]);
                    } else {
                        let k = self.joint_corner(&mut m, chest, c[i], c[j], f.at[i], f.at[j]);
                        indices.push(k);
                    }
                }
            }
            let made = MeshPart { material, first, count: indices.len() as u32 - first, ..*part };
            lip_part.get_or_insert(made);
            parts.push(made);
        }
        if let Some(part) = lip_part
            && !rim.is_empty()
        {
            let first = indices.len() as u32;
            for rc in rim {
                // Lit as the back face it rises from: a corner of it on her chest bone, if one is.
                let c = triangles(chest).find(|t| t.0 == self.faces[rc.face].triangle).map_or([0; 3], |t| t.2);
                let from = c.iter().copied().find(|&k| chest.bones.get(k).is_some_and(|&b| b as usize == CHEST)).unwrap_or(c[0]);
                indices.push((m.positions.len() / 3) as u32);
                copy_corner(&mut m, chest, from, rc.at);
                let at = m.positions.len() - 3;
                m.positions[at..].copy_from_slice(&rc.local);
                *m.bones.last_mut().expect("a corner was added") = CHEST as u16;
            }
            parts.push(MeshPart { first, count: indices.len() as u32 - first, ..part });
        }
        m.indices = indices;
        m.parts = parts;
        m
    }
}

impl Back {
    /// A corner on her chest bone on the edge between corners `a` and `b` of `chest` (at the texel places `pa` and
    /// `pb`), the joint's share of the way from the one on her chest bone, placed, facing and shaded as her standing
    /// pose has it there; added to `m`, its number.
    fn joint_corner(&self, m: &mut Mesh, chest: &Mesh, a: usize, b: usize, pa: [f32; 2], pb: [f32; 2]) -> u32 {
        let (c, o, pc, po) = if on_chest_bone(chest, a) { (a, b, pa, pb) } else { (b, a, pb, pa) };
        let lerp = |x: f32, y: f32| x + (y - x) * JOINT_SHARE;
        let at = m.positions.len() / 3;
        copy_corner(m, chest, c, [lerp(pc[0], po[0]), lerp(pc[1], po[1])]);
        let length = |v: V3| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let p: V3 = [0, 1, 2].map(|i| lerp(self.local[c][i], self.local[o][i]));
        let n: V3 = [0, 1, 2].map(|i| lerp(self.facing[c][i], self.facing[o][i]));
        // The normal at the game's own length there (its two corners' lengths between).
        let k = if length(n) > 1e-6 { lerp(length(self.facing[c]), length(self.facing[o])) / length(n) } else { 0.0 };
        m.positions[3 * at..3 * at + 3].copy_from_slice(&p);
        m.normals[3 * at..3 * at + 3].copy_from_slice(&n.map(|v| v * k));
        for q in 0..4 {
            m.colours[4 * at + q] = lerp(f32::from(chest.colours[4 * c + q]), f32::from(chest.colours[4 * o + q])).round() as u8;
        }
        at as u32
    }
}

/// Corner `k` of `chest` is on her chest bone.
fn on_chest_bone(chest: &Mesh, k: usize) -> bool {
    chest.bones.get(k).is_none_or(|&b| b as usize == CHEST)
}

/// The edge between corners `a` and `b` of `chest` by their places (a place has one bone, so its corners one place).
fn edge(chest: &Mesh, a: usize, b: usize) -> ([u32; 3], [u32; 3]) {
    let place = |k: usize| [0, 1, 2].map(|i| chest.positions[3 * k + i].to_bits());
    let (x, y) = (place(a), place(b));
    if x <= y { (x, y) } else { (y, x) }
}

/// The triangle of corners `c` cut at the edges `cut` names: its pieces, three points each, a point (i, i) its corner
/// i, (i, j) the new corner on its edge from i to j. (An edge is cut where one corner is on her chest bone and the other
/// is not, so at most two of a triangle's three are.)
fn pieces(c: [usize; 3], cut: &impl Fn(usize, usize) -> bool) -> Vec<[(usize, usize); 3]> {
    let e = [0, 1, 2].map(|i| cut(c[i], c[(i + 1) % 3]));
    match e.iter().filter(|&&x| x).count() {
        1 => {
            let i = e.iter().position(|&x| x).unwrap_or(0);
            let (a, b, d) = (i, (i + 1) % 3, (i + 2) % 3);
            vec![[(a, a), (a, b), (d, d)], [(a, b), (b, b), (d, d)]]
        }
        2 => {
            let j = e.iter().position(|&x| !x).unwrap_or(0);
            let (a, b, d) = (j, (j + 1) % 3, (j + 2) % 3);
            vec![[(a, a), (b, b), (b, d)], [(a, a), (b, d), (d, a)], [(d, a), (b, d), (d, d)]]
        }
        _ => vec![[(0, 0), (1, 1), (2, 2)]],
    }
}

/// Corner `k` of `from` added to `m` at the texel place `place`.
fn copy_corner(m: &mut Mesh, from: &Mesh, k: usize, place: [f32; 2]) {
    m.positions.extend_from_slice(&from.positions[3 * k..3 * k + 3]);
    m.normals.extend_from_slice(&from.normals[3 * k..3 * k + 3]);
    m.places.extend_from_slice(&place);
    m.colours.extend_from_slice(&from.colours[4 * k..4 * k + 4]);
    m.bones.push(from.bones[k]);
    if !from.stacks.is_empty() {
        m.stacks.push(from.stacks[k]);
    }
}

/// The lip's ring (lip widths out) at row `j` of its band.
fn rim_out(j: f32) -> f32 {
    let (o0, o1) = (RIM_RINGS[0].0, RIM_RINGS[RIM_RINGS.len() - 1].0);
    o0 + j / (RIM_ROWS - 1) as f32 * (o1 - o0)
}

/// A texel of the lip `out` lip widths out from the creature: raw flesh under it and at its very edge, then her skin,
/// swollen and reddened, to her skin as painted round it (`painted`) at its foot; `n` and `m` the texel's own and its
/// column's grain.
fn lip_texel(out: f32, painted: [u8; 4], skin: [f32; 3], n: f32, m: f32) -> [u8; 4] {
    let painted = [0, 1, 2].map(|k| painted[k] as f32 / 255.0);
    let out = out + 0.25 * (m - 0.5);
    let raw = [0.24 + 0.06 * n, 0.045, 0.045];
    let wet = [0.55 + 0.06 * n, 0.2, 0.19];
    let swollen = mix3(skin.map(|c| c * (0.92 + 0.08 * n)), [0.70, 0.36, 0.33], 0.4);
    let c = if out < 0.0 {
        raw
    } else if out < 0.3 {
        mix3(raw, wet, out / 0.3)
    } else if out < 0.55 {
        mix3(wet, swollen, (out - 0.3) / 0.25)
    } else {
        mix3(swollen, painted, ((out - 0.55) / 0.45).min(1.0))
    };
    rgb8(c)
}

fn rgb8(c: [f32; 3]) -> [u8; 4] {
    [(c[0].clamp(0.0, 1.0) * 255.0) as u8, (c[1].clamp(0.0, 1.0) * 255.0) as u8, (c[2].clamp(0.0, 1.0) * 255.0) as u8, 255]
}

/// A texel of the torn back at `q` (her chest bone's space): her shirt, the tear's frayed edge, her skin, the wound.
fn torn_texel(shirt: [u8; 4], skin: [f32; 3], q: V3, wound: &Wound, tear: (f32, f32), look: Look, ij: (i32, i32)) -> [u8; 4] {
    // Along its body (toward its head: up her back) and across it.
    let (u, w) = wound.uw([q[0], q[1]]);
    let e_tear = ((u / tear.0).powi(2) + (w / tear.1).powi(2)).sqrt();
    let a = w.atan2(u);
    let edge = ragged(a, 1.7);
    let e = e_tear / edge;
    let n = hash(ij.0, ij.1, 7);
    let shirt_f = [shirt[0] as f32 / 255.0, shirt[1] as f32 / 255.0, shirt[2] as f32 / 255.0];
    let fray = 0.13;
    if e > 1.0 + fray {
        // Her shirt; a little darker and creased near the tear.
        let k = if e < 1.0 + 2.5 * fray { 0.82 + 0.18 * ((e - 1.0 - fray) / (1.5 * fray)) } else { 1.0 };
        return if k >= 1.0 { shirt } else { rgb8(shirt_f.map(|c| c * k)) };
    }
    if e > 1.0 {
        // The frayed edge: torn cloth, its threads loose (some her skin between).
        let thread = hash(ij.0 / 2, ij.1, 11) > 0.45;
        return if thread { rgb8(shirt_f.map(|c| c * (0.55 + 0.25 * n))) } else { rgb8(skin.map(|c| c * 0.7)) };
    }
    // Her skin, and where the creature comes out of it.
    let e_w = (u * u + w * w).sqrt() / wound.edge(a);
    let skin_n = skin.map(|c| c * (0.94 + 0.08 * n));
    // Shade in at the tear's edge (the cloth's shadow).
    let shade = 0.78 + 0.22 * ((1.0 - e) / 0.12).clamp(0.0, 1.0);
    let c = match look {
        Look::Possessed => {
            if e_w <= 1.0 {
                // Under the creature and its lip: raw flesh, darker in.
                [0.24 + 0.06 * n, 0.045, 0.045].map(|c| c * (0.7 + 0.3 * e_w))
            } else {
                // Her skin round it: swollen and reddened close to it, fading out; a few thin dark veins reaching out.
                let near = (1.0 - (e_w - 1.0) / 0.9).clamp(0.0, 1.0);
                let base = mix3(skin_n, [0.70, 0.34, 0.32], near * near * 0.6);
                let vein = (a * 6.0 + 1.6 * (e_w * 3.0 + a * 2.0).sin()).sin().abs() < 0.05 && e_w < 2.3;
                if vein { mix3(base, [0.36, 0.14, 0.2], 0.5 * ((2.3 - e_w) / 1.3).min(1.0)) } else { base }
            }
        }
        Look::Saved => {
            if e_w <= 0.5 {
                // The wound it left: dark, crusting.
                [0.22 + 0.08 * n, 0.03, 0.03]
            } else {
                // Blood on her skin: blotched round the wound, and run down her back from it (y down) in thin lines,
                // each its own length, fading as it runs.
                let blood = [0.46 + 0.08 * n, 0.04, 0.04];
                let near = (1.0 - (e_w - 0.5) / 0.45).clamp(0.0, 1.0) * (0.7 + 0.3 * hash(ij.0 / 3, ij.1 / 3, 9));
                let col = (q[0] * 330.0).floor() as i32;
                let below = q[1] - (wound.root[1] + wound.half[0] * 0.3);
                let len = 0.02 + 0.09 * hash(col, 1, 5) * hash(col, 2, 5).sqrt();
                let run = if hash(col, 0, 5) > 0.6 && (q[0] - wound.root[0]).abs() < wound.half[1] && below > 0.0 && below < len { 0.85 * (1.0 - 0.6 * below / len) } else { 0.0 };
                mix3(skin_n, blood, near.max(run))
            }
        }
    };
    rgb8(c.map(|x| x * shade))
}

fn mix3(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k]
}

/// Her shirt's row with the patch's texels (red in the patch's row, where her picture has one) filled from the nearest
/// shirt texel.
fn clean_shirt(p: &Picture) -> Vec<[u8; 4]> {
    let (w, h) = (p.width as i32, p.height as i32);
    let has_patch = p.layers > PATCH_ROW;
    let patch = |x: i32, y: i32| {
        if !has_patch {
            return false;
        }
        let c = texel(p, PATCH_ROW, x as u32, y as u32).map(|v| v as i32);
        c[0] > c[1] * 3 / 2 + 8 && c[0] > c[2] * 3 / 2 + 8
    };
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let mut c = texel(p, SHIRT_ROW, x as u32, y as u32);
            if patch(x, y) {
                'rings: for r in 1..64 {
                    for dy in -r..=r {
                        for dx in -r..=r {
                            let (a, b) = (x + dx, y + dy);
                            if (dx.abs() == r || dy.abs() == r) && (0..w).contains(&a) && (0..h).contains(&b) && !patch(a, b) {
                                c = texel(p, SHIRT_ROW, a as u32, b as u32);
                                break 'rings;
                            }
                        }
                    }
                }
            }
            out.push(c);
        }
    }
    out
}

/// `p`'s barycentric weights in the triangle `t`, held to it (a texel outside an edge takes the edge's).
fn bary(t: &[[f32; 2]; 3], p: [f32; 2]) -> [f32; 3] {
    let d = (t[1][1] - t[2][1]) * (t[0][0] - t[2][0]) + (t[2][0] - t[1][0]) * (t[0][1] - t[2][1]);
    if d.abs() < 1e-9 {
        return [1.0, 0.0, 0.0];
    }
    let l1 = ((t[1][1] - t[2][1]) * (p[0] - t[2][0]) + (t[2][0] - t[1][0]) * (p[1] - t[2][1])) / d;
    let l2 = ((t[2][1] - t[0][1]) * (p[0] - t[2][0]) + (t[0][0] - t[2][0]) * (p[1] - t[2][1])) / d;
    let b = [l1.max(0.0), l2.max(0.0), (1.0 - l1 - l2).max(0.0)];
    let s = (b[0] + b[1] + b[2]).max(1e-6);
    b.map(|x| x / s)
}

/// `p`'s barycentric weights in the triangle `t` if it lies in it (an edge's width of a hair round it counted in).
fn inside(t: &[[f32; 2]; 3], p: [f32; 2]) -> Option<[f32; 3]> {
    let d = (t[1][1] - t[2][1]) * (t[0][0] - t[2][0]) + (t[2][0] - t[1][0]) * (t[0][1] - t[2][1]);
    if d.abs() < 1e-12 {
        return None;
    }
    let l1 = ((t[1][1] - t[2][1]) * (p[0] - t[2][0]) + (t[2][0] - t[1][0]) * (p[1] - t[2][1])) / d;
    let l2 = ((t[2][1] - t[0][1]) * (p[0] - t[2][0]) + (t[0][0] - t[2][0]) * (p[1] - t[2][1])) / d;
    let b = [l1, l2, 1.0 - l1 - l2];
    b.iter().all(|&x| x >= -1e-4).then_some(b)
}

/// Her skin's colour: her forearm's (`forearm`, her part `05LZEN`) texels at its faces' middles, on average.
pub fn skin_colour(forearm: Option<&Mesh>, picture: &Picture) -> [f32; 3] {
    let (mut sum, mut n) = ([0.0f32; 3], 0.0f32);
    if let Some(m) = forearm {
        for (_, part, c) in triangles(m) {
            let layer = m.materials.get(m.parts[part].material as usize).map_or(0, |x| x.layer);
            let uv = [0, 1].map(|a| c.iter().map(|&k| m.places[2 * k + a]).sum::<f32>() / 3.0);
            if uv[0] < 0.0 || uv[1] < 0.0 || uv[0] >= picture.width as f32 || uv[1] >= picture.height as f32 {
                continue;
            }
            let p = texel(picture, layer, uv[0] as u32, uv[1] as u32);
            if p[3] > 0 {
                for k in 0..3 {
                    sum[k] += p[k] as f32 / 255.0;
                }
                n += 1.0;
            }
        }
    }
    if n == 0.0 { [0.85, 0.66, 0.55] } else { sum.map(|s| s / n) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// His saved values by default; read as SH Studio reads them, each held to its range; a bad one keeps his.
    #[test]
    fn the_design_from_the_settings() {
        assert_eq!(Design::from_settings(|_| None), SAVED);
        let d = Design::from_settings(|k| match k {
            "cybil.depth" => Some("60 %".into()),
            "cybil.size" => Some("400".into()),
            "cybil.up" => Some("-3cm".into()),
            "cybil.turn" => Some("left".into()),
            _ => None,
        });
        assert_eq!((d.depth, d.size, d.up, d.turn, d.torn), (60.0, 130.0, -3.0, SAVED.turn, SAVED.torn));
    }

    /// With no place, angle or depth and at the game's size, the root is the Remaster's place, its head up her back;
    /// deeper moves it into her back, leaning tips its head out.
    #[test]
    fn the_creature_sits_where_the_design_puts_it() {
        let v = Design { depth: 0.0, angle: 0.0, size: 100.0, up: 0.0, across: 0.0, turn: 0.0, torn: 0.0 };
        let f = creature_frame(&v);
        assert!((0..3).all(|a| (f.t[a] - BASE_AT[a]).abs() < 1e-6));
        assert!((f.rotate([0.0, 0.0, 1.0])[1] + 1.0).abs() < 1e-5);
        assert!(creature_frame(&Design { depth: 50.0, ..v }).t[2] > f.t[2]);
        assert!(creature_frame(&Design { angle: 30.0, ..v }).rotate([0.0, 0.0, 1.0])[2] < -0.4);
        let g = creature_frame(&SAVED).game();
        assert_eq!(g.translation, [-3, -30, -14], "his place in the game's units");
    }

    /// Her back's edge to a corner on her arm's bone: the faces either side of it (her back's, and the front one that
    /// shares it) cut at one new corner on her chest bone, three quarters of the way from her chest bone's corner, placed
    /// and facing as she stands, at its share of each face's texels; her back's edge on her chest bone not cut.
    #[test]
    fn her_back_keeps_its_form_by_her_arms() {
        // Corners 0 and 1 behind her chest bone, 2 by her armhole on her arm's bone (3), 3 in front of her chest bone.
        let local: [V3; 4] = [[0.0, -0.3, -0.1], [0.0, 0.0, -0.1], [0.1, -0.15, -0.08], [0.1, -0.15, 0.2]];
        let facing: [V3; 4] = [[0.0, 0.0, -1.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let mut positions: Vec<f32> = local.iter().flatten().copied().collect();
        positions[6..9].copy_from_slice(&[0.5, 0.5, 0.5]);
        let chest = Mesh {
            positions,
            normals: vec![0.0; 12],
            places: vec![0.0, 0.0, 0.0, 32.0, 16.0, 16.0, 30.0, 16.0],
            colours: vec![128; 16],
            bones: vec![1, 1, 3, 1],
            indices: vec![0, 1, 2, 2, 1, 3],
            parts: vec![MeshPart { material: 0, first: 0, count: 6, group: 0, behind: 0 }],
            materials: vec![Material { picture: "pictures3d/her".into(), layer: SHIRT_ROW, ..Material::default() }],
            ..Mesh::default()
        };
        let her = Picture { width: 64, height: 64, layers: 3, texels: vec![255; 64 * 64 * 4 * 3] };
        let back = Back::new(&chest, &local, &facing, &her);
        assert_eq!(back.faces(), 1);
        let m = back.mesh(&chest, "pictures3d/torn", &[]);
        assert_eq!(m.indices.len(), 3 * (3 + 2), "her back's face in three, the front one in two");
        let want: V3 = [0.075, -0.1125, -0.085];
        let new: Vec<usize> = (4..m.positions.len() / 3)
            .filter(|&k| (0..3).all(|i| (m.positions[3 * k + i] - want[i]).abs() < 1e-5))
            .collect();
        assert_eq!(new.len(), 3 + 2, "one place: the corner of each piece there (three of her back's face, two of the front one's)");
        for &k in &new {
            assert_eq!(m.bones[k], 1);
            let n = &m.normals[3 * k..3 * k + 3];
            assert!((n[0] - 0.9487).abs() < 1e-3 && n[1].abs() < 1e-6 && (n[2] + 0.3162).abs() < 1e-3, "{n:?}");
        }
        assert!(new.iter().any(|&k| m.places[2 * k..2 * k + 2] == [12.0, 20.0]), "the front face's texels");
        assert!(m.indices.iter().all(|&k| (k as usize) < m.positions.len() / 3));
    }

    /// A chest of two faces behind her chest bone (her shirt's row) and one in front: the two go on the torn back's
    /// picture, the front one stays; the tear shows her skin round the creature, her shirt farther off; saved, no
    /// raw wound but blood.
    #[test]
    fn her_back_tears() {
        let corners: [V3; 6] = [[-0.1, -0.3, -0.1], [0.1, -0.3, -0.1], [-0.1, 0.0, -0.1], [0.1, 0.0, -0.1], [0.0, -0.1, 0.1], [0.05, -0.1, 0.1]];
        let places = [[0.0, 0.0], [32.0, 0.0], [0.0, 32.0], [32.0, 32.0], [40.0, 40.0], [44.0, 40.0]];
        let chest = Mesh {
            positions: corners.iter().flatten().copied().collect(),
            normals: vec![0.0; 18],
            places: places.iter().flatten().copied().collect(),
            colours: vec![128; 24],
            bones: vec![1; 6],
            indices: vec![0, 1, 2, 2, 1, 3, 4, 5, 3],
            parts: vec![MeshPart { material: 0, first: 0, count: 9, group: 0, behind: 0 }],
            materials: vec![Material { picture: "pictures3d/her".into(), layer: SHIRT_ROW, ..Material::default() }],
            ..Mesh::default()
        };
        let mut her = Picture { width: 64, height: 64, layers: 3, texels: vec![0; 64 * 64 * 4 * 3] };
        for t in her.texels.chunks_mut(4) {
            t.copy_from_slice(&[40, 60, 120, 255]);
        }
        let back = Back::new(&chest, &corners, &[[0.0; 3]; 6], &her);
        assert_eq!(back.faces(), 2);
        let m = back.mesh(&chest, "pictures3d/torn", &[]);
        assert_eq!(m.parts.len(), 2);
        assert_eq!((m.parts[0].count, m.parts[1].count), (3, 6));
        assert_eq!(m.materials[1].picture, "pictures3d/torn");
        assert_eq!(m.positions.len(), (6 + 6) * 3);
        // A creature lying on her back at its middle, its belly through her skin.
        let creature = [[0.0, -0.18, -0.13], [0.02, -0.1, -0.06], [-0.02, -0.1, -0.06]];
        let skin = [0.8, 0.6, 0.5];
        let d = Design { torn: 0.0, ..SAVED };
        let wound = back.wound(&[creature.to_vec()], [0.0, -1.0, 0.0]).expect("it crosses her skin");
        let p = back.picture(&wound, skin, &d, Look::Possessed);
        let shirt = p.texels.chunks(4).filter(|t| t[..3] == [40, 60, 120]).count();
        let flesh = p.texels.chunks(4).filter(|t| t[3] == 255 && u32::from(t[0]) > 2 * u32::from(t[1]) && t[0] > 60).count();
        assert!(shirt > 100 && flesh > 0, "shirt {shirt}, wound {flesh}");
        let wider = back.picture(&wound, skin, &Design { torn: 100.0, ..d }, Look::Possessed);
        assert!(wider.texels.chunks(4).filter(|t| t[..3] == [40, 60, 120]).count() < shirt, "more torn: less shirt");
        let saved = back.picture(&wound, skin, &d, Look::Saved);
        assert_ne!(saved.texels, p.texels);
        // Possessed, the lip round the wound: a part of its own on the torn back's picture, every corner on her chest
        // bone, standing out of her skin at its top and inside the tear.
        let rim = back.rim(&wound);
        assert_eq!(rim.len(), RIM_SEGMENTS * (RIM_RINGS.len() - 1) * 6);
        let with_lip = back.mesh(&chest, "pictures3d/torn", &rim);
        let lip = with_lip.parts.last().unwrap();
        assert_eq!((with_lip.parts.len(), lip.count as usize), (3, rim.len()));
        assert_eq!(with_lip.materials[lip.material as usize].picture, "pictures3d/torn");
        let first = with_lip.indices[lip.first as usize] as usize;
        assert!(with_lip.bones[first..].iter().all(|&b| b as usize == CHEST));
        let top = rim.iter().map(|c| back.skin_z(c.local[0], c.local[1]) - c.local[2]).fold(f32::MIN, f32::max);
        assert!(top > 0.001 && top < 0.01, "the lip stands {top} m out of her skin");
        let tear = wound.tear(d.torn);
        for c in &rim {
            let (u, v) = wound.uw([c.local[0], c.local[1]]);
            assert!(((u / tear.0).powi(2) + (v / tear.1).powi(2)).sqrt() < 1.0, "the lip in the tear");
        }
    }
}
