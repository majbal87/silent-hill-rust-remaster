// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! A design the owner chose in SH Studio (its On Harry page: ~/projects/sh-studio, port/studio/src/on_harry_model.rs and
//! on_harry_page.rs, the same rules here): its shape, its picture and the places it can sit on Harry, read from its
//! folder's plain files (README.txt in SH Studio's port/studio/data/on-harry), and his pick of it (the settings'
//! `on_harry.<item>` line, as SH Studio's on-harry.txt writes it).
//!
//! A design's own space: centimetres, y up, z forward, x to Harry's left. The game's: metres, y down, Harry facing +z.
//!
//! Fixed numbers, who decided them: the pick's size range (50 to 150 %) is SH Studio's page's.

/// A point or a direction.
pub type V3 = [f32; 3];

/// A turn and a place (rows times a point, then the place).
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

    pub fn rotate(&self, v: V3) -> V3 {
        let m = &self.m;
        [0, 1, 2].map(|r| m[r][0] * v[0] + m[r][1] * v[1] + m[r][2] * v[2])
    }

    pub fn apply(&self, v: V3) -> V3 {
        add(self.rotate(v), self.t)
    }

    /// This system's, then `local`'s in it.
    pub fn then(&self, local: &Frame) -> Frame {
        let m = std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| self.m[r][k] * local.m[k][c]).sum()));
        Frame { m, t: self.apply(local.t) }
    }

    /// A turn given in a design's axes (degrees): `pitch` about x (+ tips the front down), `yaw` about y (+ turns the
    /// front to Harry's left), `roll` about z; roll first.
    pub fn turn(pitch: f32, yaw: f32, roll: f32) -> Frame {
        let r = |a: f32| a.to_radians().sin_cos();
        let (sp, cp) = r(pitch);
        let (sy, cy) = r(yaw);
        let (sr, cr) = r(roll);
        let px = Frame { m: [[1.0, 0.0, 0.0], [0.0, cp, -sp], [0.0, sp, cp]], t: [0.0; 3] };
        let py = Frame { m: [[cy, 0.0, sy], [0.0, 1.0, 0.0], [-sy, 0.0, cy]], t: [0.0; 3] };
        let pr = Frame { m: [[cr, -sr, 0.0], [sr, cr, 0.0], [0.0, 0.0, 1.0]], t: [0.0; 3] };
        py.then(&px).then(&pr)
    }
}

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn scale(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn normalize(a: V3) -> V3 {
    let l = dot(a, a).sqrt();
    if l > 0.0 { scale(a, 1.0 / l) } else { a }
}

/// A design's axes (centimetres) into the game's (metres): x to his left is the game's -x, up is -y.
pub fn from_design(v: V3) -> V3 {
    [-v[0] / 100.0, -v[1] / 100.0, v[2] / 100.0]
}

/// The game's axes back into a design's.
pub fn to_design(v: V3) -> V3 {
    [-v[0] * 100.0, -v[1] * 100.0, v[2] * 100.0]
}

/// A turn given in a design's axes as the same turn in the game's (x and y flipped).
pub fn turn_in_game(t: &Frame) -> Frame {
    let s = [-1.0f32, -1.0, 1.0];
    let mut m = t.m;
    for (r, row) in m.iter_mut().enumerate() {
        for (c, v) in row.iter_mut().enumerate() {
            *v *= s[r] * s[c];
        }
    }
    Frame { m, t: [0.0; 3] }
}

/// An RGBA picture (alpha 0: a hole).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rgba {
    pub w: u32,
    pub h: u32,
    pub px: Vec<[u8; 4]>,
}

/// A triangle corner: where, its normal, its texel place (0 to 1 across the picture).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corner {
    pub p: V3,
    pub n: V3,
    pub uv: [f32; 2],
}

/// What holds a design at a pocket placement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    /// A breast pocket of his jacket round a long lamp (his picture's hip pocket and leather).
    Case,
    /// His own back pocket (his trousers').
    Trousers,
}

impl Holder {
    fn parse(v: &str) -> Option<Holder> {
        match v.trim().to_ascii_lowercase().as_str() {
            "case" | "leather case" => Some(Holder::Case),
            "trousers" | "back pocket" => Some(Holder::Trousers),
            _ => None,
        }
    }
}

/// A place a design can sit on Harry: the bone it hangs on, where its origin goes and its turn there (a design's
/// centimetres and degrees in the bone's own axes), its size there, the point of it that holds on to him when the pick
/// makes it smaller or larger, and at a pocket its neck (below it the design is in the pocket) and what the pocket is.
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub name: String,
    pub bone: usize,
    pub at: V3,
    pub turn: V3,
    pub size: f32,
    pub hold: V3,
    pub pocket: Option<f32>,
    pub holder: Holder,
}

impl Placement {
    /// Its system on the bone (the bone's own axes, metres) at `k` times its size (its hold kept where it was).
    pub fn frame(&self, k: f32) -> Frame {
        let turn = turn_in_game(&Frame::turn(self.turn[0], self.turn[1], self.turn[2]));
        let mut local = turn;
        for row in &mut local.m {
            for v in row {
                *v *= self.size * k;
            }
        }
        local.t = add(from_design(self.at), scale(turn.rotate(from_design(self.hold)), self.size * (1.0 - k)));
        local
    }
}

/// Harry's bones by the names a placement uses (his parts' names: 01CHEST, 02HEAD, ...).
const BONES: [&str; 18] = [
    "root",
    "chest",
    "head",
    "left shoulder",
    "left upper arm",
    "left forearm",
    "left hand",
    "right shoulder",
    "right upper arm",
    "right forearm",
    "right hand",
    "hips",
    "left thigh",
    "left shin",
    "left foot",
    "right thigh",
    "right shin",
    "right foot",
];

/// His chest bone, a placement's bone when it names none.
const CHEST: usize = 1;

fn numbers<const N: usize>(v: &str, what: &str) -> Result<[f32; N], String> {
    let n: Vec<f32> = v
        .split([' ', ',', '\t'])
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<f32>().map_err(|_| format!("{what}: {v:?} is not {N} numbers")))
        .collect::<Result<_, _>>()?;
    n.try_into().map_err(|_| format!("{what}: {v:?} is not {N} numbers"))
}

/// placements.txt: `[name]`, then `key = value` lines (bone, at, turn, size, hold, pocket, holder, about).
pub fn parse_placements(text: &str) -> Result<Vec<Placement>, String> {
    let mut out: Vec<Placement> = Vec::new();
    for line in text.lines() {
        let l = line.split('#').next().unwrap_or("").trim();
        if l.is_empty() {
            continue;
        }
        if let Some(name) = l.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            out.push(Placement { name: name.trim().to_string(), bone: CHEST, at: [0.0; 3], turn: [0.0; 3], size: 1.0, hold: [0.0; 3], pocket: None, holder: Holder::Case });
            continue;
        }
        let p = out.last_mut().ok_or_else(|| format!("{l:?} before the first [Placement name]"))?;
        let Some((k, v)) = l.split_once('=') else { return Err(format!("{l:?}: not key = value")) };
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
        match k.as_str() {
            "bone" => {
                p.bone = match v.parse::<usize>() {
                    Ok(n) if n < BONES.len() => n,
                    _ => BONES.iter().position(|n| n.eq_ignore_ascii_case(v)).ok_or_else(|| format!("bone {v:?}: none such"))?,
                }
            }
            "at" => p.at = numbers::<3>(v, "at")?,
            "turn" => p.turn = numbers::<3>(v, "turn")?,
            "size" => p.size = numbers::<1>(v, "size")?[0],
            "hold" => p.hold = numbers::<3>(v, "hold")?,
            "pocket" => p.pocket = Some(numbers::<1>(v, "pocket")?[0]),
            "holder" => p.holder = Holder::parse(v).ok_or_else(|| format!("holder {v:?}: case or trousers"))?,
            "about" => {}
            _ => return Err(format!("{k:?}: not a placement's key")),
        }
    }
    Ok(out)
}

/// mesh.obj (v, vt, vn, f; faces of 3 or more corners, fanned): three corners a triangle. A texel place's v counts
/// down the picture (the file's up).
pub fn parse_obj(text: &str) -> Result<Vec<Corner>, String> {
    let (mut v, mut vt, mut vn) = (Vec::<V3>::new(), Vec::<[f32; 2]>::new(), Vec::<V3>::new());
    let mut out = Vec::new();
    for (ln, line) in text.lines().enumerate() {
        let mut w = line.split_whitespace();
        let Some(tag) = w.next() else { continue };
        let rest: Vec<&str> = w.collect();
        let f = |i: usize| rest.get(i).and_then(|s| s.parse::<f32>().ok()).ok_or_else(|| format!("line {}: {line:?}", ln + 1));
        match tag {
            "v" => v.push([f(0)?, f(1)?, f(2)?]),
            "vt" => vt.push([f(0)?, 1.0 - f(1)?]),
            "vn" => vn.push([f(0)?, f(1)?, f(2)?]),
            "f" => {
                let idx = |s: &str, n: usize| -> Result<Option<usize>, String> {
                    match s.split('/').nth(n).filter(|x| !x.is_empty()) {
                        None => Ok(None),
                        Some(x) => x.parse::<usize>().ok().filter(|&i| i >= 1).map(|i| Some(i - 1)).ok_or_else(|| format!("line {}: {line:?}", ln + 1)),
                    }
                };
                let mut corners = Vec::new();
                for s in &rest {
                    let at = idx(s, 0)?.ok_or_else(|| format!("line {}: a corner with no vertex", ln + 1))?;
                    let p = *v.get(at).ok_or_else(|| format!("line {}: no such vertex", ln + 1))?;
                    let uv = idx(s, 1)?.and_then(|i| vt.get(i).copied()).unwrap_or([0.0, 0.0]);
                    let n = idx(s, 2)?.and_then(|i| vn.get(i).copied());
                    corners.push((p, uv, n));
                }
                if corners.len() < 3 {
                    return Err(format!("line {}: a face of fewer than 3 corners", ln + 1));
                }
                let face_n = normalize(cross(sub(corners[1].0, corners[0].0), sub(corners[2].0, corners[0].0)));
                for k in 1..corners.len() - 1 {
                    for &(p, uv, n) in [&corners[0], &corners[k], &corners[k + 1]] {
                        out.push(Corner { p, n: normalize(n.unwrap_or(face_n)), uv });
                    }
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

/// A design's folder as read: its name (the folder's), its item.txt, mesh.obj and placements.txt, and its picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesignFiles {
    pub id: String,
    pub item: String,
    pub mesh: String,
    pub placements: String,
    pub picture: Rgba,
}

/// A design: which item it is (Flashlight, Radio, ...), its triangles, its picture and its places.
#[derive(Clone, Debug, PartialEq)]
pub struct Design {
    pub id: String,
    pub item: String,
    pub corners: Vec<Corner>,
    pub picture: Rgba,
    pub placements: Vec<Placement>,
}

impl Design {
    pub fn read(f: &DesignFiles) -> Result<Design, String> {
        let item = f
            .item
            .lines()
            .map(|l| l.split('#').next().unwrap_or("").trim())
            .filter_map(|l| l.split_once('='))
            .find(|(k, _)| k.trim().eq_ignore_ascii_case("item"))
            .map_or_else(|| "Item".to_string(), |(_, v)| v.trim().to_string());
        let corners = parse_obj(&f.mesh).map_err(|e| format!("{}/mesh.obj: {e}", f.id))?;
        let placements = parse_placements(&f.placements).map_err(|e| format!("{}/placements.txt: {e}", f.id))?;
        if placements.is_empty() {
            return Err(format!("{}/placements.txt: no placement", f.id));
        }
        if f.picture.px.is_empty() || f.picture.px.len() != (f.picture.w * f.picture.h) as usize {
            return Err(format!("{}/picture.png: no picture", f.id));
        }
        Ok(Design { id: f.id.clone(), item, corners, picture: f.picture.clone(), placements })
    }
}

/// An RGB colour.
pub type Rgb = [u8; 3];

/// `rrggbb` (a made record's name).
pub fn hex(c: Rgb) -> String {
    format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn parse_hex(v: &str) -> Option<Rgb> {
    let v = v.trim().strip_prefix('#')?;
    if v.len() != 6 {
        return None;
    }
    let b = |i: usize| u8::from_str_radix(v.get(i..i + 2)?, 16).ok();
    Some([b(0)?, b(2)?, b(4)?])
}

/// The pick of one item: its design (folder), the placement (by name), its size there (percent of the design's own
/// size at that placement), at a pocket in it or outside it, its colour (None: the design's own) and its breast
/// pocket's (None: his jacket's leather).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    pub design: String,
    pub placement: String,
    pub size: u16,
    pub outside: bool,
    pub colour: Option<Rgb>,
    pub case: Option<Rgb>,
}

const SIZE_MIN: u16 = 50;
const SIZE_MAX: u16 = 150;

impl Pick {
    /// `design | placement | size% | in the pocket` (or `outside the pocket`) ` | colour #rrggbb` (or `colour default`)
    /// ` | case #rrggbb` (or `case default`): after the placement each field known by its words (no size: 100%; no
    /// pocket word: in it; no colour: its own).
    pub fn parse(line: &str) -> Option<Pick> {
        let mut f = line.split('|').map(str::trim);
        let (design, placement) = (f.next().filter(|s| !s.is_empty())?, f.next()?);
        let mut pick = Pick { design: design.to_string(), placement: placement.to_string(), size: 100, outside: false, colour: None, case: None };
        for v in f {
            if let Some(c) = v.strip_prefix("colour") {
                pick.colour = parse_hex(c);
            } else if let Some(c) = v.strip_prefix("case") {
                pick.case = parse_hex(c);
            } else if v.starts_with("outside") {
                pick.outside = true;
            } else if let Ok(n) = v.trim_end_matches('%').trim().parse::<u16>() {
                pick.size = n.clamp(SIZE_MIN, SIZE_MAX);
            }
        }
        Some(pick)
    }

    /// Its size as a factor of the design's own.
    pub fn scale(&self) -> f32 {
        self.size as f32 / 100.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_read_as_sh_studio_writes_them() {
        let p = Pick::parse("flashlight-1-game | Left breast pocket | 85% | in the pocket | colour default | case default").unwrap();
        assert_eq!(p, Pick { design: "flashlight-1-game".into(), placement: "Left breast pocket".into(), size: 85, outside: false, colour: None, case: None });
        let p = Pick::parse("radio-1-game | Back pocket, right | 100% | outside the pocket | colour #ac2222 | case #3e281a").unwrap();
        assert_eq!((p.placement.as_str(), p.outside, p.colour, p.case), ("Back pocket, right", true, Some([0xac, 0x22, 0x22]), Some([0x3e, 0x28, 0x1a])));
        assert_eq!(Pick::parse("x | y | 400%").unwrap().size, 150);
        assert!(Pick::parse("").is_none());
    }

    #[test]
    fn placements_read() {
        let p = parse_placements("[Left pocket]\nbone = chest\nat = 8 -28 12\nturn = 10 0 0\nsize = 1.1\npocket = -1.76\nholder = case\nabout = a line\n\n[Hip]\nbone = 11\nholder = trousers\n").unwrap();
        assert_eq!((p[0].bone, p[0].at, p[0].turn, p[0].size, p[0].pocket), (1, [8.0, -28.0, 12.0], [10.0, 0.0, 0.0], 1.1, Some(-1.76)));
        assert_eq!((p[1].bone, p[1].holder), (11, Holder::Trousers));
        assert!(parse_placements("bone = 1").is_err());
        assert!(parse_placements("[x]\nbone = elbow").is_err());
    }

    #[test]
    fn size_keeps_the_hold() {
        let p = parse_placements("[Pocket]\nbone = chest\nat = 8 28 12\nturn = 15 10 0\nhold = 0 2 -3\n").unwrap()[0].clone();
        let at = |k: f32, q: V3| p.frame(k).apply(from_design(q));
        for k in [0.5f32, 0.85, 1.5] {
            let (a, b) = (at(1.0, p.hold), at(k, p.hold));
            assert!(dot(sub(a, b), sub(a, b)).sqrt() < 1e-6, "{k}: {a:?} {b:?}");
        }
    }

    #[test]
    fn obj_faces_fan_into_triangles() {
        let c = parse_obj("v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nvt 0 0\nvt 1 1\nf 1/1 2/1 3/2 4/2\n").unwrap();
        assert_eq!(c.len(), 6);
        assert_eq!(c[2].uv, [1.0, 0.0], "v counts down the picture");
        assert!((c[0].n[2] - 1.0).abs() < 1e-6, "the face's normal");
    }

    #[test]
    fn turns_are_turns() {
        let front = Frame::turn(90.0, 0.0, 0.0).rotate([0.0, 0.0, 1.0]);
        assert!((front[1] + 1.0).abs() < 1e-5, "{front:?}");
        let front = turn_in_game(&Frame::turn(90.0, 0.0, 0.0)).rotate([0.0, 0.0, 1.0]);
        assert!((front[1] - 1.0).abs() < 1e-5, "{front:?}");
    }
}
