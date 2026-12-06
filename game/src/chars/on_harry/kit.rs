// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! What holds Harry's things, and their colours, as SH Studio's On Harry page has them (its on_harry_kit.rs, the same
//! rules here): a long lamp's breast pocket, the radio in his own back pocket, and the colour the owner gives an item or
//! its pocket.
//!
//! The breast pocket is a box of his jacket round the lamp's body below its neck (a design's centimetres), drawn from
//! his own picture: its front his jacket's hip pocket with its flap and brass zip pull, its sides the jacket's leather.
//!
//! The back pocket is his own: nothing is added to him. The radio is pressed into his seat (`pressed_in`) and his seat's
//! own triangles on that side become cloth over it (`seat_cloth`): below the pocket's mouth (the radio's neck) lifted
//! over its body and running taut back onto him, his own texels; its top and antenna out of the mouth.
//!
//! A colour: the design's main colour (the hue most of its coloured texels share) moved to the colour chosen, each texel
//! keeping its own light and shade; its greys, metals, glass and other colours stay. The pocket's colour: its leather.
//!
//! Fixed numbers, who decided them: every number here is the owner's design tool's (SH Studio's), as he saw them there:
//! the pocket's texels in his picture, the cloth's thickness, margin, roundings, fall and grid, the colour ramps.

use super::design::{Corner, Rgb, Rgba, V3};

// ------------------------------------------------------------------------------------------------- colours

fn lum(c: [f32; 3]) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

/// Hue (degrees), saturation and value of a colour.
fn hsv(c: [u8; 4]) -> (f32, f32, f32) {
    let [r, g, b] = [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0];
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let s = if max > 0.0 { d / max } else { 0.0 };
    let h = if d <= 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, s, max)
}

fn hue_apart(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

fn ramp(x: f32, a: f32, b: f32) -> f32 {
    ((x - a) / (b - a)).clamp(0.0, 1.0)
}

/// How much each texel belongs to the picture's main colour (0 to 1).
fn main_colour_share(p: &Rgba) -> Vec<f32> {
    let mut bins = [0f32; 36];
    for c in &p.px {
        let (h, s, v) = hsv(*c);
        if c[3] > 0 && s > 0.25 && v > 0.15 {
            bins[(h / 10.0) as usize % 36] += s * v;
        }
    }
    let peak = (0..36).max_by(|&a, &b| bins[a].total_cmp(&bins[b])).unwrap_or(0);
    let (mut x, mut y) = (0f32, 0f32);
    for c in &p.px {
        let (h, s, v) = hsv(*c);
        if c[3] > 0 && s > 0.25 && v > 0.15 && hue_apart(h, peak as f32 * 10.0 + 5.0) < 25.0 {
            x += s * v * h.to_radians().cos();
            y += s * v * h.to_radians().sin();
        }
    }
    let main = y.atan2(x).to_degrees();
    p.px.iter()
        .map(|c| {
            let (h, s, v) = hsv(*c);
            if c[3] == 0 { 0.0 } else { ramp(s, 0.15, 0.35) * ramp(v, 0.06, 0.14) * (1.0 - ramp(hue_apart(h, main), 30.0, 60.0)) }
        })
        .collect()
}

/// The picture with its main colour moved to `to`, each texel keeping its light and shade; the rest as it was.
pub fn recolour(p: &Rgba, to: Rgb) -> Rgba {
    let share = main_colour_share(p);
    let f = |c: [u8; 4]| [c[0] as f32, c[1] as f32, c[2] as f32];
    let (sum, n) = p.px.iter().zip(&share).fold((0f32, 0f32), |(s, n), (c, w)| (s + w * lum(f(*c)), n + w));
    if n <= 0.0 {
        return p.clone();
    }
    let mean = (sum / n).max(1.0);
    let to = [to[0] as f32, to[1] as f32, to[2] as f32];
    let px = p
        .px
        .iter()
        .zip(&share)
        .map(|(c, &w)| {
            let k = lum(f(*c)) / mean;
            let mut o = *c;
            for i in 0..3 {
                o[i] = (c[i] as f32 * (1.0 - w) + (to[i] * k).min(255.0) * w).round() as u8;
            }
            o
        })
        .collect();
    Rgba { w: p.w, h: p.h, px }
}

// ------------------------------------------------------------------------------------------------- the breast pocket

/// The pocket's texels in his picture, its colour rows one under the other (row r's texels at y = r x its height): its
/// front the pocket his jacket has at his hip (flap and brass zip pull), its sides the jacket's plain leather beside
/// it, its mouth the dark of the jacket's edge.
pub const POCKET_FRONT: [f32; 4] = [61.0, 1752.0, 70.0, 1766.0];
pub const POCKET_SIDE: [f32; 4] = [72.0, 1757.0, 78.0, 1764.0];
pub const POCKET_MOUTH: [f32; 4] = [58.0, 1762.0, 59.0, 1770.0];

/// His picture (rows one under the other) with the pocket's texels moved to `to`, each keeping its light and shade
/// against the leather's mean; the brass zip pull kept.
pub fn holder_picture(harry: &Rgba, to: Rgb) -> Rgba {
    let mut p = harry.clone();
    let f = |c: [u8; 4]| [c[0] as f32, c[1] as f32, c[2] as f32];
    let brass = |c: [u8; 4]| c[0] as f32 > c[2] as f32 + 40.0 && lum(f(c)) > 110.0;
    let to = [to[0] as f32, to[1] as f32, to[2] as f32];
    for r in [POCKET_FRONT, POCKET_SIDE, POCKET_MOUTH] {
        let at = |x: u32, y: u32| (y * p.w + x) as usize;
        let (mut sum, mut n) = (0f32, 0f32);
        for y in r[1] as u32..r[3] as u32 {
            for x in r[0] as u32..r[2] as u32 {
                if let Some(c) = p.px.get(at(x, y)).copied().filter(|c| c[3] > 0 && !brass(*c)) {
                    sum += lum(f(c));
                    n += 1.0;
                }
            }
        }
        let mean = (sum / n.max(1.0)).max(1.0);
        for y in r[1] as u32..r[3] as u32 {
            for x in r[0] as u32..r[2] as u32 {
                let i = at(x, y);
                if let Some(c) = p.px.get(i).copied().filter(|c| c[3] > 0 && !brass(*c)) {
                    let k = lum(f(c)) / mean;
                    p.px[i] = [(to[0] * k).min(255.0) as u8, (to[1] * k).min(255.0) as u8, (to[2] * k).min(255.0) as u8, c[3]];
                }
            }
        }
    }
    p
}

/// The bounds of a design's points below `neck`: lowest and highest; None if none.
fn body_bounds(body: &[V3], neck: f32) -> Option<(V3, V3)> {
    let pts: Vec<&V3> = body.iter().filter(|p| p[1] < neck).collect();
    if pts.is_empty() {
        return None;
    }
    let lo = pts.iter().fold([f32::MAX; 3], |a, p| [a[0].min(p[0]), a[1].min(p[1]), a[2].min(p[2])]);
    let hi = pts.iter().fold([f32::MIN; 3], |a, p| [a[0].max(p[0]), a[1].max(p[1]), a[2].max(p[2])]);
    Some((lo, hi))
}

/// How far a design's back is pressed into him (placements put it 0.3 cm in, as a clip does).
const PRESSED: f32 = 0.3;

/// The breast pocket of his jacket round a long lamp's body (its points `body`) below `neck`: a box of his jacket from
/// the lamp's back to just in front of it, a little wider and deeper, its top at the neck, no back. Its texel places
/// are his picture's texels (rows one under the other), at their middles.
pub fn case_shape(body: &[V3], neck: f32) -> Vec<Corner> {
    let Some((lo, hi)) = body_bounds(body, neck) else { return Vec::new() };
    let (x0, x1, y0, y1, z0, z1) = (lo[0] - 0.25, hi[0] + 0.25, lo[1] - 0.3, neck, lo[2], hi[2] + 0.25);
    let mut out = Vec::new();
    // A face: corners bottom left, bottom right, top right, top left seen from outside; the texels' rect from its top
    // left.
    let mut face = |q: [V3; 4], n: V3, r: [f32; 4]| {
        let uv = |u: f32, v: f32| [u + 0.5, v + 0.5];
        let t = [uv(r[0], r[3] - 1.0), uv(r[2] - 1.0, r[3] - 1.0), uv(r[2] - 1.0, r[1]), uv(r[0], r[1])];
        for k in [0, 1, 2, 0, 2, 3] {
            out.push(Corner { p: q[k], n, uv: t[k] });
        }
    };
    // Seen from in front his left (+x) is on the right.
    face([[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]], [0.0, 0.0, 1.0], POCKET_FRONT);
    face([[x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]], [1.0, 0.0, 0.0], POCKET_SIDE);
    face([[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]], [-1.0, 0.0, 0.0], POCKET_SIDE);
    face([[x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0]], [0.0, 1.0, 0.0], POCKET_MOUTH);
    face([[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]], [0.0, -1.0, 0.0], POCKET_SIDE);
    out
}

/// The breast pocket's back, for the pocket seen on its own (the item view: on him it lies on his jacket and has
/// none): the box `case` closed behind in the jacket's plain leather.
pub fn case_back(case: &[Corner]) -> Vec<Corner> {
    if case.is_empty() {
        return Vec::new();
    }
    let lo = case.iter().fold([f32::MAX; 3], |a, c| [a[0].min(c.p[0]), a[1].min(c.p[1]), a[2].min(c.p[2])]);
    let hi = case.iter().fold([f32::MIN; 3], |a, c| [a[0].max(c.p[0]), a[1].max(c.p[1]), a[2].max(c.p[2])]);
    let r = POCKET_SIDE;
    let t = [[r[0] + 0.5, r[3] - 0.5], [r[2] - 0.5, r[3] - 0.5], [r[2] - 0.5, r[1] + 0.5], [r[0] + 0.5, r[1] + 0.5]];
    // Seen from behind his left (+x) is on the left.
    let q = [[hi[0], lo[1], lo[2]], [lo[0], lo[1], lo[2]], [lo[0], hi[1], lo[2]], [hi[0], hi[1], lo[2]]];
    [0, 1, 2, 0, 2, 3].into_iter().map(|k| Corner { p: q[k], n: [0.0, 0.0, -1.0], uv: t[k] }).collect()
}

// ------------------------------------------------------------------------------------------------- his back pocket

/// In his back pocket the radio is pressed into his seat until its face stands this far out of his trousers.
const IN_POCKET_PROUD: f32 = 1.8;
/// The cloth over it: this thick over the radio's face and sides, a little wider and lower than its body, its corners
/// rounded this much; from its edges it runs taut back onto him, down IN_POCKET_FALL for each IN_POCKET_FALL out, its
/// bend over the edge rounded over CLOTH_BEND.
const CLOTH: f32 = 0.15;
const CLOTH_MARGIN: f32 = 0.2;
const CLOTH_ROUND: f32 = 0.25;
const CLOTH_BEND: f32 = 0.5;
const IN_POCKET_FALL: f32 = 1.6;
/// His seat's triangles near the radio are made into a grid this fine (centimetres at most).
const CLOTH_STEP: f32 = 0.5;

/// A design's corners pressed into his seat: set back until its face stands IN_POCKET_PROUD out of his trousers.
pub fn pressed_in(corners: &[Corner], neck: f32) -> Vec<Corner> {
    let body: Vec<V3> = corners.iter().map(|c| c.p).collect();
    let Some((_, hi)) = body_bounds(&body, neck) else { return corners.to_vec() };
    let sink = (hi[2] - PRESSED - IN_POCKET_PROUD).max(0.0);
    corners.iter().map(|c| Corner { p: [c.p[0], c.p[1], c.p[2] - sink], ..*c }).collect()
}

/// The radio's face (centimetres out of its back) pressed into him.
pub fn pressed_face(body: &[V3], neck: f32) -> f32 {
    body_bounds(body, neck).map_or(0.0, |(_, hi)| hi[2].min(PRESSED + IN_POCKET_PROUD))
}

/// A corner of his seat's cloth with the radio in the pocket: a point of his seat triangle `tri` (its corners' weights
/// `w`), lifted `lift` design centimetres out along the radio's face, its texel place `uv`, its normal: his own there
/// tipped by the cloth's slope `n` (how much toward the design's x and y), or with `n`'s z 1, the pocket's inside
/// facing `n`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeatCorner {
    pub tri: usize,
    pub w: [f32; 3],
    pub lift: f32,
    pub uv: [f32; 2],
    pub n: V3,
}

#[derive(Clone, Copy, Debug)]
struct Pt {
    w: [f32; 3],
    p: V3,
    uv: [f32; 2],
}

/// How far the cloth's top stands out at (x, y) over the radio's body (across `lo..hi` in x, up from `lo` in y to the
/// neck; its face at `face`): over the body CLOTH out of its face, falling round its sides and foot.
fn tent(x: f32, y: f32, lo: [f32; 2], hi: [f32; 2], face: f32, neck: f32) -> f32 {
    let (cx, half) = ((lo[0] + hi[0]) / 2.0, (hi[0] - lo[0]) / 2.0 + CLOTH_MARGIN);
    let (foot, top) = (lo[1] - CLOTH_MARGIN, neck + 10.0);
    let (cy, hh) = ((foot + top) / 2.0, (top - foot) / 2.0);
    let q = [(x - cx).abs() - half + CLOTH_ROUND, (y - cy).abs() - hh + CLOTH_ROUND];
    let sd = (q[0].max(0.0).powi(2) + q[1].max(0.0).powi(2)).sqrt() + q[0].max(q[1]).min(0.0) - CLOTH_ROUND;
    let height = face + CLOTH;
    let out = if sd <= 0.0 {
        0.0
    } else if sd < CLOTH_BEND {
        sd * sd / (2.0 * CLOTH_BEND)
    } else {
        sd - CLOTH_BEND / 2.0
    };
    height - (height + 1.0) / IN_POCKET_FALL * out
}

/// A triangle cut by the plane where `y` of its points is `at`: its pieces on each side, as triangles.
fn cut_at<T: Copy>(t: [T; 3], at: f32, y: impl Fn(&T) -> f32, mix: impl Fn(&T, &T, f32) -> T) -> Vec<[T; 3]> {
    let above = t.map(|c| y(&c) >= at);
    if above.iter().all(|&a| a) || above.iter().all(|&a| !a) {
        return vec![t];
    }
    let lone = (0..3).find(|&i| above[i] != above[(i + 1) % 3] && above[i] != above[(i + 2) % 3]).unwrap_or(0);
    let (a, b, c) = (t[lone], t[(lone + 1) % 3], t[(lone + 2) % 3]);
    let k = |p: &T, q: &T| (at - y(p)) / (y(q) - y(p));
    let (ab, ac) = (mix(&a, &b, k(&a, &b)), mix(&a, &c, k(&a, &c)));
    vec![[a, ab, ac], [ab, b, c], [ab, c, ac]]
}

/// His seat on the pocket's side with the radio in it, as cloth: his triangles there (`tris`: each corner's place in
/// the radio's design centimetres and its texel place) made into a fine grid where the radio is, the grid's points
/// under the pocket's mouth (the neck) lifted out over the radio's body (across `lo..hi`, up from `lo` to the neck, its
/// face at `face`) and falling back onto him round it; above the mouth his seat as it is. The mouth is cut open: its
/// lip stands out with the radio, and the pocket's inside closes the gap between the lip and his seat behind it.
/// Triangles, three corners each.
pub fn seat_cloth(tris: &[[(V3, [f32; 2]); 3]], lo: [f32; 2], hi: [f32; 2], face: f32, neck: f32) -> Vec<SeatCorner> {
    let reach = 2.0 * IN_POCKET_FALL + CLOTH_MARGIN;
    let near = |t: &[(V3, [f32; 2]); 3]| {
        let (x0, x1) = (t.iter().map(|c| c.0[0]).fold(f32::MAX, f32::min), t.iter().map(|c| c.0[0]).fold(f32::MIN, f32::max));
        let (y0, y1) = (t.iter().map(|c| c.0[1]).fold(f32::MAX, f32::min), t.iter().map(|c| c.0[1]).fold(f32::MIN, f32::max));
        x1 > lo[0] - reach && x0 < hi[0] + reach && y1 > lo[1] - reach && y0 < neck + 0.5
    };
    let edge = |a: V3, b: V3| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    // One grid for every triangle near the radio, so the triangles that share an edge meet point for point.
    let longest = tris.iter().filter(|t| near(t)).flat_map(|t| [edge(t[0].0, t[1].0), edge(t[1].0, t[2].0), edge(t[2].0, t[0].0)]).fold(0.0f32, f32::max);
    let n = ((longest / CLOTH_STEP).ceil() as usize).clamp(1, 48);
    let lift_at = |p: V3| (tent(p[0], p[1].min(neck), lo, hi, face, neck) - p[2]).max(0.0);
    let normal_at = |p: V3| {
        let e = 0.05;
        let (x, y) = (p[0], p[1].min(neck));
        let dx = (tent(x + e, y, lo, hi, face, neck) - tent(x - e, y, lo, hi, face, neck)) / (2.0 * e);
        let dy = (tent(x, y + e, lo, hi, face, neck) - tent(x, y - e, lo, hi, face, neck)) / (2.0 * e);
        [-dx, -dy, 0.0]
    };
    let mix = |a: &Pt, b: &Pt, k: f32| {
        let l = |x: f32, y: f32| x + (y - x) * k;
        Pt { w: [0, 1, 2].map(|i| l(a.w[i], b.w[i])), p: [0, 1, 2].map(|i| l(a.p[i], b.p[i])), uv: [l(a.uv[0], b.uv[0]), l(a.uv[1], b.uv[1])] }
    };
    let mut out = Vec::new();
    for (i, t) in tris.iter().enumerate() {
        let pt = |w: [f32; 3]| Pt {
            w,
            p: [0, 1, 2].map(|a| w[0] * t[0].0[a] + w[1] * t[1].0[a] + w[2] * t[2].0[a]),
            uv: [0, 1].map(|a| w[0] * t[0].1[a] + w[1] * t[1].1[a] + w[2] * t[2].1[a]),
        };
        let plain = |q: &Pt| SeatCorner { tri: i, w: q.w, lift: 0.0, uv: q.uv, n: [0.0; 3] };
        if !near(t) {
            out.extend([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|w| plain(&pt(w))));
            continue;
        }
        let g = |a: usize, b: usize| pt([a as f32 / n as f32, b as f32 / n as f32, (n - a - b) as f32 / n as f32]);
        let mut grid = Vec::new();
        for a in 0..n {
            for b in 0..n - a {
                grid.push([g(a, b), g(a + 1, b), g(a, b + 1)]);
                if a + b + 1 < n {
                    grid.push([g(a + 1, b), g(a + 1, b + 1), g(a, b + 1)]);
                }
            }
        }
        for sub in grid {
            for piece in cut_at(sub, neck, |q| q.p[1], mix) {
                let below = piece.iter().map(|q| q.p[1]).sum::<f32>() / 3.0 < neck;
                let corner = |q: &Pt| {
                    let lift = if below { lift_at(q.p) } else { 0.0 };
                    SeatCorner { lift, n: if lift > 0.0 { normal_at(q.p) } else { [0.0; 3] }, ..plain(q) }
                };
                let c = piece.map(|q| corner(&q));
                out.extend(c);
                // The pocket's inside at the mouth: from the lip (lifted) back to his seat behind it, facing down into
                // the pocket.
                if below {
                    for k in 0..3 {
                        let (a, b) = (c[k], c[(k + 1) % 3]);
                        let on = |q: &Pt| (q.p[1] - neck).abs() < 1e-4;
                        if on(&piece[k]) && on(&piece[(k + 1) % 3]) && a.lift.max(b.lift) > 0.01 {
                            let inside = |q: SeatCorner, lift: f32| SeatCorner { lift, n: [0.0, -1.0, 1.0], ..q };
                            out.extend([inside(a, a.lift), inside(b, b.lift), inside(b, 0.0), inside(a, a.lift), inside(b, 0.0), inside(a, 0.0)]);
                        }
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recolour moves the main colour and keeps greys and other colours.
    #[test]
    fn recolour_moves_the_main_colour_only() {
        let orange = [[230u8, 150, 70, 255], [180, 110, 50, 255], [210, 130, 60, 255], [200, 125, 55, 255]];
        let mut px: Vec<[u8; 4]> = (0..40).map(|i| orange[i % 4]).collect();
        px.extend([[150, 150, 154, 255], [60, 190, 90, 255], [0, 0, 0, 0]]);
        let p = Rgba { w: px.len() as u32, h: 1, px };
        let q = recolour(&p, [40, 60, 200]);
        assert_eq!(&q.px[40..], &p.px[40..], "the grey, the green and the hole");
        for i in 0..4 {
            assert!(q.px[i][2] > q.px[i][0] + 60, "{:?} blue", q.px[i]);
        }
    }

    /// The breast pocket covers the lamp's body below its neck, its top at the neck.
    #[test]
    fn the_case_covers_the_body() {
        let body: Vec<V3> = vec![[-2.0, -10.0, -4.3], [2.0, -10.0, -1.9], [-2.0, -1.8, -4.3], [2.0, -1.8, -1.9], [-1.5, 1.9, 0.0], [1.5, 1.9, -4.4]];
        let case = case_shape(&body, -1.76);
        assert_eq!(case.len(), 30, "five faces");
        let lo = case.iter().fold([f32::MAX; 3], |a, c| [a[0].min(c.p[0]), a[1].min(c.p[1]), a[2].min(c.p[2])]);
        let hi = case.iter().fold([f32::MIN; 3], |a, c| [a[0].max(c.p[0]), a[1].max(c.p[1]), a[2].max(c.p[2])]);
        assert!(lo[0] < -2.0 && hi[0] > 2.0 && lo[1] < -10.0 && hi[2] > -1.9, "{lo:?} {hi:?}");
        assert!((hi[1] + 1.76).abs() < 1e-5, "its top at the neck: {hi:?}");
        assert!(case.iter().all(|c| c.uv[1] > 1750.0 && c.uv[1] < 1771.0), "the jacket's texels");
    }

    /// Pressed into his seat, a radio keeps its shape, set back until its face stands IN_POCKET_PROUD out of him.
    #[test]
    fn pressed_in_sets_the_radio_back() {
        let c = |p: V3| Corner { p, n: [0.0, 0.0, 1.0], uv: [0.0, 0.0] };
        let radio = [c([-2.0, -4.0, 0.0]), c([2.0, -4.0, 3.4]), c([0.0, 9.0, 1.0])];
        let s = pressed_in(&radio, 1.0);
        let sink = 3.4 - PRESSED - IN_POCKET_PROUD;
        for (a, b) in radio.iter().zip(&s) {
            assert!((a.p[2] - sink - b.p[2]).abs() < 1e-5, "{a:?} {b:?}");
        }
        assert!((pressed_face(&radio.map(|c| c.p), 1.0) - (PRESSED + IN_POCKET_PROUD)).abs() < 1e-5);
    }

    /// His seat as cloth over the radio: below the mouth every point over the radio's body stands out of its face;
    /// above the mouth and away from it his seat stays; neighbouring triangles meet point for point.
    #[test]
    fn seat_cloth_covers_the_radio_below_the_mouth() {
        let (lo, hi, face, neck) = ([-2.3, -4.25], [2.3, -4.1], 2.1, 1.25);
        let q = |x: f32, y: f32| ([x, y, 0.3], [x, y]);
        let seat = vec![[q(-9.0, -12.0), q(9.0, -12.0), q(9.0, 6.0)], [q(-9.0, -12.0), q(9.0, 6.0), q(-9.0, 6.0)]];
        let cloth = seat_cloth(&seat, lo, hi, face, neck);
        assert_eq!(cloth.len() % 3, 0);
        let at = |c: &SeatCorner| {
            let t = &seat[c.tri];
            let p: V3 = [0, 1, 2].map(|a| c.w[0] * t[0].0[a] + c.w[1] * t[1].0[a] + c.w[2] * t[2].0[a]);
            [p[0], p[1], p[2] + c.lift]
        };
        let mut over = 0;
        for c in &cloth {
            let p = at(c);
            if p[1] > neck + 1e-3 {
                assert_eq!(c.lift, 0.0, "his seat as it is: {p:?}");
            }
            if c.n[2] == 0.0 && p[1] < neck - 1e-3 && p[1] > lo[1] && p[0].abs() < hi[0] {
                assert!(p[2] >= face + CLOTH - 1e-4, "over the radio: {p:?}");
                over += 1;
            }
        }
        assert!(over > 100, "a fine grid over the radio: {over}");
        let edge = |tri: usize| {
            let mut v: Vec<[i32; 3]> = cloth.iter().filter(|c| c.tri == tri && c.n[2] == 0.0).map(at).filter(|p| (p[0] - (p[1] + 3.0)).abs() < 1e-3).map(|p| p.map(|x| (x * 1000.0).round() as i32)).collect();
            v.sort();
            v.dedup();
            v
        };
        assert!(edge(0).len() > 10);
        assert_eq!(edge(0), edge(1));
    }
}
