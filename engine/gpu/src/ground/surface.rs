// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The contact shade of a room's or a model's faces laid on a surface (docs/notes/coplanar-faces.md, "Faces laid on a
//! surface"): a notice, a plaque, a door's picture, a pool of blood is drawn on the wall or floor it lies on, so it is
//! shaded as that is, place by place. Its own chart was traced where it really lies, under the surface, and is dark. So as
//! a bake is read (off the drawing's thread), each laid face's chart is made again from the charts of the surface's faces
//! over it (`shade_room`, `shade_model`), and what a still model takes of such a face from what it takes of those
//! (`takes`). Nothing else of the grounding knows of it: its corners read its own chart, as every face's.
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use engine::assets::Mesh;

use super::still::share;
use super::{GUTTER, RoomGround, read_room, room_file};
use crate::resources;

/// A laid face: its corners on the card (a triangle's last `u32::MAX`) and the surface's faces over it (halves of quads),
/// the frontmost first: each its corners and, for each of the laid face's corners, where that lies among them (weights;
/// under 0: off it).
pub(crate) struct LaidFace {
    pub corners: [u32; 4],
    pub under: Vec<([u32; 3], [[f32; 3]; 4])>,
}

/// `mesh`'s laid faces (`resources::flats_laid`).
pub(super) fn laid_faces(mesh: &Mesh) -> Vec<LaidFace> {
    let (_, _, _, restacked) = resources::flats_laid(mesh);
    if restacked.iter().all(|r| r.ground.is_empty()) {
        return Vec::new();
    }
    let (drawn, _, faces) = resources::faces_of(mesh, mesh.positions.len() / 3);
    laid_of(&drawn, &faces, restacked)
}

/// The laid faces among `restacked` (`resources::flats_laid`) of a mesh drawn by `drawn` and `faces` (`faces_of`).
pub(crate) fn laid_of(drawn: &[u32], faces: &[[u32; 4]], restacked: Vec<resources::Restacked>) -> Vec<LaidFace> {
    let half = |first: usize| Some([*drawn.get(first)?, *drawn.get(first + 1)?, *drawn.get(first + 2)?]);
    let laid = restacked.into_iter().filter(|r| !r.ground.is_empty());
    laid.filter_map(|r| {
        let corners = *faces.get(half(r.first)?[0] as usize)?;
        Some(LaidFace { corners, under: r.ground.into_iter().filter_map(|(first, w)| Some((half(first)?, w))).collect() })
    })
    .collect()
}

/// `face`'s chart of inside `size` (gutter and all, row after row): each texel what `read` gives at its place on the
/// surface (three corners and the weights among them).
fn chart(face: &LaidFace, size: [u32; 2], read: impl Fn([u32; 3], [f32; 3]) -> [f32; 2]) -> Vec<[f32; 2]> {
    let quad = face.corners[3] != u32::MAX;
    let whole = ((size[0] + 2 * GUTTER) * (size[1] + 2 * GUTTER)) as usize;
    (0..whole)
        .map(|i| {
            let (u, v) = share(size, quad, i);
            let at = if quad { [(1.0 - u) * (1.0 - v), u * (1.0 - v), (1.0 - u) * v, u * v] } else { [1.0 - u - v, u, v, 0.0] };
            let place = |w: &[[f32; 3]; 4]| -> [f32; 3] { std::array::from_fn(|c| (0..4).map(|k| w[k][c] * at[k]).sum()) };
            // The frontmost face it lies on; on an edge between two, where rounding leaves it off both, the nearest.
            let off = |w: &[f32; 3]| -w.iter().copied().fold(f32::INFINITY, f32::min);
            let all = || face.under.iter().map(|(corners, w)| (corners, place(w)));
            let on = all().find(|(_, w)| off(w) <= 1e-4).or_else(|| all().min_by(|a, b| off(&a.1).total_cmp(&off(&b.1))));
            on.map_or([1.0; 2], |(corners, w)| {
                let w = w.map(|x| x.max(0.0));
                let sum = w[0] + w[1] + w[2];
                read(*corners, w.map(|x| x / sum))
            })
        })
        .collect()
}

/// A picture of two numbers a texel, `width` across, read between its texels at (`x`, `y`).
fn between(texel: impl Fn(usize) -> [f32; 2], width: usize, height: usize, x: f32, y: f32) -> [f32; 2] {
    let (x, y) = (x - 0.5, y - 0.5);
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let at = |x: f32, y: f32| texel((y.clamp(0.0, height as f32 - 1.0) as usize) * width + x.clamp(0.0, width as f32 - 1.0) as usize);
    let (a, b, c, d) = (at(x0, y0), at(x0 + 1.0, y0), at(x0, y0 + 1.0), at(x0 + 1.0, y0 + 1.0));
    std::array::from_fn(|k| (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy)
}

/// The place `w` among the places `at` of three corners.
fn among(at: [[f32; 2]; 3], w: [f32; 3]) -> [f32; 2] {
    std::array::from_fn(|k| at[0][k] * w[0] + at[1][k] * w[1] + at[2][k] * w[2])
}

/// The bytes of a chart's texels.
fn bytes(texel: [f32; 2]) -> [u8; 2] {
    texel.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// The inside size of the chart of the face with these corners in room bake `room` (none: it has none).
pub(super) fn size_in(room: &RoomGround, corners: &[u32; 4]) -> Option<[u32; 2]> {
    let place = |k: usize| room.places.get(corners[k] as usize);
    let (a, b, c) = (place(0)?, place(1)?, place(2)?);
    let size = [(b[0] - a[0]).round(), (c[1] - a[1]).round()];
    (size[0] >= 1.0 && size[1] >= 1.0).then(|| size.map(|v| v as u32))
}

/// Room bake `room` as read, its laid faces `laid` shaded as the surfaces they lie on.
fn shade_room(room: &mut RoomGround, laid: &[LaidFace]) {
    let (width, height) = (room.width as usize, room.height as usize);
    let mut made = Vec::with_capacity(laid.len());
    for face in laid {
        let Some(size) = size_in(room, &face.corners) else { continue };
        let read = |corners: [u32; 3], w: [f32; 3]| {
            let at = among(corners.map(|c| room.places.get(c as usize).copied().unwrap_or([0.0; 2])), w);
            between(|i| [0, 1].map(|k| room.texels.get(i * 2 + k).map_or(1.0, |&t| f32::from(t) / 255.0)), width, height, at[0], at[1])
        };
        made.push((room.places[face.corners[0] as usize].map(|v| v.round() as i64 - i64::from(GUTTER)), size, chart(face, size, read)));
    }
    for (at, size, texels) in made {
        let across = (size[0] + 2 * GUTTER) as usize;
        for (i, texel) in texels.into_iter().enumerate() {
            let (x, y) = (at[0] + (i % across) as i64, at[1] + (i / across) as i64);
            if (0..width as i64).contains(&x) && (0..height as i64).contains(&y) {
                let to = (y as usize * width + x as usize) * 2;
                room.texels[to..to + 2].copy_from_slice(&bytes(texel));
            }
        }
    }
}

/// Room `name`'s bake read from `records` and its laid faces (off the drawing's thread), those shaded as their surfaces:
/// `laid` as its mesh's load found them (`ahead`), else worked from its mesh read again.
pub(super) fn read_shaded(records: &Path, name: &str, laid: Option<Arc<Vec<LaidFace>>>) -> Option<(RoomGround, Arc<Vec<LaidFace>>)> {
    let mut room = read_room(&room_file(records, name))?;
    let laid = laid.unwrap_or_else(|| {
        let mesh = engine::named::file_of(records, name).ok().and_then(|f| std::fs::read(f).ok()).and_then(|b| engine::named::decode::<Mesh>(&b).ok());
        Arc::new(mesh.map_or_else(Vec::new, |m| laid_faces(&m)))
    });
    shade_room(&mut room, &laid);
    Some((room, laid))
}

/// The charts of some faces, each with its corners, its inside size and its texels (gutter and all): read between at a
/// place on one of the faces, none where none of them is that face.
struct Charts<'a> {
    of: HashMap<u32, (usize, usize)>,
    charts: Vec<([u32; 2], &'a [[f32; 2]])>,
}

impl<'a> Charts<'a> {
    fn new(faces: impl Iterator<Item = (&'a [u32], [u32; 2], &'a [[f32; 2]])>) -> Charts<'a> {
        let mut out = Charts { of: HashMap::new(), charts: Vec::new() };
        for (corners, size, texels) in faces {
            for (k, &c) in corners.iter().enumerate() {
                out.of.insert(c, (out.charts.len(), k));
            }
            out.charts.push((size, texels));
        }
        out
    }

    fn read(&self, corners: [u32; 3], w: [f32; 3]) -> Option<[f32; 2]> {
        let &(n, _) = self.of.get(&corners[0])?;
        let (size, texels) = self.charts[n];
        let inside = |c: u32| {
            let k = self.of.get(&c).filter(|x| x.0 == n)?.1;
            Some([(GUTTER + (k as u32 & 1) * size[0]) as f32, (GUTTER + (k as u32 >> 1) * size[1]) as f32])
        };
        let at = among([inside(corners[0])?, inside(corners[1])?, inside(corners[2])?], w);
        let whole = size.map(|s| (s + 2 * GUTTER) as usize);
        Some(between(|i| texels.get(i).copied().unwrap_or([1.0; 2]), whole[0], whole[1], at[0], at[1]))
    }
}

/// A model's charts as read (`faces`: its faces' corners, whether a quad, and inside size; `own`: their texels one after
/// the other), those of its faces laid on others of its own shaded as those.
pub(super) fn shade_model(faces: &[([u32; 4], bool, [u32; 2])], own: &mut [[f32; 2]], laid: &[LaidFace]) {
    if laid.is_empty() {
        return;
    }
    let mut from = Vec::with_capacity(faces.len());
    let mut at = 0;
    for (_, _, size) in faces {
        from.push(at);
        at += ((size[0] + 2 * GUTTER) * (size[1] + 2 * GUTTER)) as usize;
    }
    let made: Vec<(usize, Vec<[f32; 2]>)> = {
        let charts = Charts::new(faces.iter().zip(&from).map(|((c, quad, size), &at)| (&c[..if *quad { 4 } else { 3 }], *size, own.get(at..).unwrap_or(&[]))));
        let of = |face: &LaidFace| faces.iter().position(|f| f.0[0] == face.corners[0]);
        laid.iter().filter_map(|face| of(face).map(|n| (from[n], chart(face, faces[n].2, |c, w| charts.read(c, w).unwrap_or([1.0; 2]))))).collect()
    };
    for (at, texels) in made {
        if let Some(to) = own.get_mut(at..at + texels.len()) {
            to.copy_from_slice(&texels);
        }
    }
}

/// What a still model takes of the laid faces `laid` of a room (bake `room`), from what it takes of the room's faces they
/// lie on (`taken`: corners, inside size, texels): each laid face over one of those, with its chart's inside size and
/// what is taken of each of its texels.
pub(super) fn takes<'a>(room: &RoomGround, laid: &'a [LaidFace], taken: &[(&[u32], [u32; 2], &[[f32; 2]])]) -> Vec<(&'a LaidFace, [u32; 2], Vec<[f32; 2]>)> {
    let charts = Charts::new(taken.iter().copied());
    let over = laid.iter().filter(|l| l.under.iter().any(|(c, _)| charts.of.contains_key(&c[0])));
    over.filter_map(|l| size_in(room, &l.corners).map(|size| (l, size, chart(l, size, |c, w| charts.read(c, w).unwrap_or([0.0; 2]))))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a laid face's chart costs as the rooms' bakes are read (off the drawing's thread): every room of the prepared
    /// data read as before and as now, and how its laid faces were shaded and are (contact, 0 to 255, on the mean).
    #[test]
    #[ignore = "reads the prepared data (SH_RECORDS)"]
    fn read_shaded_cost() {
        let records = std::path::PathBuf::from(std::env::var("SH_RECORDS").expect("SH_RECORDS: the prepared data folder"));
        let mut names: Vec<String> = std::fs::read_dir(records.join("grounding")).unwrap().filter_map(|e| Some(format!("meshes/{}", e.ok()?.file_name().to_str()?.strip_suffix(".bin")?))).collect();
        names.sort();
        let (mut plain, mut more, mut worst, mut rooms, mut faces) = (0.0f64, 0.0f64, (0.0f64, String::new()), 0usize, 0usize);
        let (mut before, mut after) = (Vec::new(), Vec::new());
        for name in &names {
            let least = |f: &dyn Fn()| {
                let once = |_| {
                    let started = std::time::Instant::now();
                    f();
                    started.elapsed().as_secs_f64()
                };
                (0..3).map(once).fold(f64::INFINITY, f64::min)
            };
            let was = least(&|| drop(std::hint::black_box(read_room(&room_file(&records, name)))));
            let now = least(&|| drop(std::hint::black_box(read_shaded(&records, name, None))));
            (plain, more) = (plain + was, more + now - was);
            if now - was > worst.0 {
                worst = (now - was, name.clone());
            }
            let (Some(raw), Some((room, laid))) = (read_room(&room_file(&records, name)), read_shaded(&records, name, None)) else { continue };
            rooms += usize::from(!laid.is_empty());
            for face in laid.iter() {
                let Some(size) = size_in(&room, &face.corners) else { continue };
                faces += 1;
                let at = room.places[face.corners[0] as usize].map(|v| v as usize);
                let mean = |r: &RoomGround| {
                    let texels = (0..size[1] as usize).flat_map(|y| (0..size[0] as usize).map(move |x| (at[1] + y) * r.width as usize + at[0] + x));
                    texels.map(|i| f64::from(r.texels[i * 2])).sum::<f64>() / f64::from(size[0] * size[1])
                };
                before.push(mean(&raw));
                after.push(mean(&room));
            }
        }
        let dark = |v: &[f64]| v.iter().filter(|&&m| m < 64.0).count();
        println!("{} rooms, {rooms} with laid faces ({faces}): dark (under 64) {} before, {} now", names.len(), dark(&before), dark(&after));
        println!("reading: {:.1} ms a room, {:.1} ms more on the mean, {:.1} ms at most ({})", plain * 1e3 / names.len() as f64, more * 1e3 / names.len() as f64, worst.0 * 1e3, worst.1);
        assert!(faces > 0 && dark(&after) * 4 < dark(&before));
    }
}
