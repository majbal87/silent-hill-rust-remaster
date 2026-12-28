// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The model and picture of Harry's flashlight and radio made from the player's prepared game, in memory at each start
//! (a few milliseconds for both), so the app carries nothing of the game's for them. Both are the item screen's own: its
//! model turned, sized to Harry and set on the point it hangs by, and the 64 x 64 corner of the items' picture it wears.
//! The same as SH Studio writes for the owner's two designs (its port/tools/scripts/on_harry_designs.py: `game_flashlight`
//! and `game_radio`), text for text and texel for texel. What is ours in them, the sizes, the turns, the raised antenna,
//! is here; where each hangs on him is its placements.txt.

use std::fmt::Write as _;
use std::path::Path;

use engine::assets::{Mesh, Picture};
use engine::named::read_record;
use game::chars::on_harry::Rgba;

type V3 = [f64; 3];

/// The flashlight's length and the radio's height without its antenna, centimetres.
const FLASHLIGHT_LENGTH: f64 = 12.0;
const RADIO_HEIGHT: f64 = 8.5;
/// How far the radio's raised antenna leans out from him, degrees.
const ANTENNA_LEAN: f64 = 15.0;
/// The side of the items' picture a model wears.
const SIDE: usize = 64;

/// A corner of a triangle: its place, its texel in the item's part of the picture (0 to 1, down) and its normal.
#[derive(Clone, Copy)]
struct Corner {
    at: V3,
    texel: [f64; 2],
    normal: V3,
}

/// The model (as a mesh.obj's text) and the picture of the item that a design's `made.txt` names: `item` (flashlight or
/// radio) and `model`, the words the model's text begins with. From the game prepared under `data`.
pub fn make(data: &Path, made: &str) -> Result<(String, Rgba), String> {
    let value = |key: &str| {
        let line = made.lines().filter(|l| !l.trim_start().starts_with('#')).filter_map(|l| l.split_once('='));
        line.map(|(k, v)| (k.trim(), v.trim())).find(|(k, _)| *k == key).map(|(_, v)| v).ok_or_else(|| format!("made.txt: no {key}"))
    };
    let (record, place): (&str, fn(&[Corner]) -> Vec<Corner>) = match value("item")? {
        "flashlight" => ("ITEM-UNQE0.0", flashlight),
        "radio" => ("ITEM-UNQE1.0", radio),
        other => return Err(format!("made.txt: no item {other}")),
    };
    let mesh: Mesh = read_record(data, record).map_err(|e| format!("{record}: {e}"))?;
    let material = mesh.materials.first().ok_or_else(|| format!("{record}: no picture"))?;
    let name = material.picture.rsplit('/').next().unwrap_or(&material.picture);
    let picture: Picture = read_record(data, name).map_err(|e| format!("{name}: {e}"))?;
    let place3 = |list: &[f32], i: usize| -> Option<V3> { list.get(i * 3..i * 3 + 3).map(|v| [f64::from(v[0]), f64::from(v[1]), f64::from(v[2])]) };
    // (The model in the game's own units, 256 to the metre.)
    let mut corners = mesh
        .indices
        .iter()
        .map(|&i| {
            let i = i as usize;
            let texel = mesh.places.get(i * 2..i * 2 + 2)?;
            Some(Corner { at: place3(&mesh.positions, i)?.map(|v| v * 256.0), texel: [f64::from(texel[0]), f64::from(texel[1])], normal: place3(&mesh.normals, i)? })
        })
        .collect::<Option<Vec<_>>>()
        .filter(|c| !c.is_empty() && c.len() % 3 == 0)
        .ok_or_else(|| format!("{record}: not a model"))?;
    // The square of the picture the item wears, and each corner's texel in it (its middle).
    let from = [0, 1].map(|k| (corners.iter().map(|c| c.texel[k]).fold(f64::MAX, f64::min) / SIDE as f64).floor() * SIDE as f64);
    for c in &mut corners {
        c.texel = [0, 1].map(|k| (c.texel[k] - from[k] + 0.5) / SIDE as f64);
    }
    let part = part_of(&picture, material.layer as usize, from.map(|v| v as usize)).ok_or_else(|| format!("{name}: too small for {record}"))?;
    Ok((text(value("model")?, &place(&corners)), part))
}

/// The 64 x 64 texels of `picture`'s colour row `layer` from `from` (across, down), each colour spread over the whole of
/// its 8 bits; a clear texel all 0.
fn part_of(picture: &Picture, layer: usize, from: [usize; 2]) -> Option<Rgba> {
    let (w, h) = (picture.width as usize, picture.height as usize);
    if from[0] + SIDE > w || from[1] + SIDE > h {
        return None;
    }
    let texel = |i: usize| {
        let at = ((layer * h + from[1] + i / SIDE) * w + from[0] + i % SIDE) * 4;
        let t = picture.texels.get(at..at + 4)?;
        let whole = |c: u8| (u32::from(c >> 3) * 255 / 31) as u8;
        Some(if t[3] == 0 { [0; 4] } else { [whole(t[0]), whole(t[1]), whole(t[2]), 255] })
    };
    let px = (0..SIDE * SIDE).map(texel).collect::<Option<Vec<_>>>()?;
    Some(Rgba { w: SIDE as u32, h: SIDE as u32, px })
}

/// The flashlight: its lens forward and its body hanging down, from the lens's middle.
fn flashlight(c: &[Corner]) -> Vec<Corner> {
    let lens = least(c, 1);
    let mut front: Vec<V3> = Vec::new();
    for c in c.iter().filter(|c| c.at[1] <= lens + 2.0) {
        if !front.contains(&c.at) {
            front.push(c.at);
        }
    }
    let middle = mean(&front);
    let size = FLASHLIGHT_LENGTH / (most(c, 2) - least(c, 2));
    let turned = |v: V3| [v[0], v[2], -v[1]];
    c.iter().map(|c| Corner { at: turned(sub(c.at, middle)).map(|v| v * size), normal: unit(turned(c.normal)), ..*c }).collect()
}

/// The radio: stood up with its face out, from the middle of its back; its antenna, folded down its side in the game,
/// raised from the top and leaned out from him.
fn radio(c: &[Corner]) -> Vec<Corner> {
    // (The antenna is what lies past the body's side.)
    let in_body = |c: &Corner| c.at[0] <= 119.0;
    let body: Vec<Corner> = c.iter().copied().filter(in_body).collect();
    let (low, high) = ([0, 1, 2].map(|k| least(&body, k)), [0, 1, 2].map(|k| most(&body, k)));
    let size = RADIO_HEIGHT / (high[2] - low[2]);
    let back = [(low[0] + high[0]) / 2.0, high[1], (low[2] + high[2]) / 2.0];
    // (0 is added so that nothing is written as a minus nought.)
    let turned = |v: V3| [-v[0], -v[2], -v[1]];
    let stood = |c: &Corner| Corner { at: turned(sub(c.at, back)).map(|v| (v + 0.0) * size), normal: unit(turned(c.normal)), ..*c };
    let (mut out, mut antenna) = (Vec::new(), Vec::new());
    for t in c.chunks_exact(3) {
        if t.iter().any(in_body) { &mut out } else { &mut antenna }.extend(t.iter().map(stood));
    }
    // Its two ends as it is folded: the hinge at the top, the tip below.
    let end = |near: &dyn Fn(f64) -> bool| mean(&antenna.iter().map(|c| c.at).filter(|at| near(at[1])).collect::<Vec<_>>());
    let (top, bottom) = (most(&antenna, 1), least(&antenna, 1));
    let (hinge, tip) = (end(&|y| y > top - 0.3), end(&|y| y < bottom + 0.3));
    let along = unit(sub(tip, hinge));
    let up = [0.0, 1.0, 0.0];
    let lean = ANTENNA_LEAN.to_radians();
    let out_from_him = [0.0, lean.cos(), lean.sin()];
    let foot = [-((high[0] - low[0]) * size / 2.0 - 0.4), RADIO_HEIGHT / 2.0, hinge[2]];
    out.extend(antenna.iter().map(|c| {
        let straight = add(foot, turn(sub(c.at, hinge), along, up));
        Corner { at: add(foot, turn(sub(straight, foot), up, out_from_him)), normal: turn(turn(c.normal, along, up), up, out_from_him), ..*c }
    }));
    out
}

/// The model's text: a line of words, then each corner's place, texel (up the picture, as the format has it) and normal,
/// then the triangles.
fn text(words: &str, corners: &[Corner]) -> String {
    let mut o = format!("# {words}\n");
    let line = |o: &mut String, args: std::fmt::Arguments<'_>| o.write_fmt(args).expect("a text takes every line");
    corners.iter().for_each(|c| line(&mut o, format_args!("v {:.3} {:.3} {:.3}\n", c.at[0], c.at[1], c.at[2])));
    corners.iter().for_each(|c| line(&mut o, format_args!("vt {:.5} {:.5}\n", c.texel[0], 1.0 - c.texel[1])));
    corners.iter().for_each(|c| line(&mut o, format_args!("vn {:.4} {:.4} {:.4}\n", c.normal[0], c.normal[1], c.normal[2])));
    (1..=corners.len()).step_by(3).for_each(|n| line(&mut o, format_args!("f {0}/{0}/{0} {1}/{1}/{1} {2}/{2}/{2}\n", n, n + 1, n + 2)));
    o
}

fn least(c: &[Corner], k: usize) -> f64 {
    c.iter().map(|c| c.at[k]).fold(f64::MAX, f64::min)
}

fn most(c: &[Corner], k: usize) -> f64 {
    c.iter().map(|c| c.at[k]).fold(f64::MIN, f64::max)
}

fn mean(list: &[V3]) -> V3 {
    [0, 1, 2].map(|k| list.iter().map(|v| v[k]).sum::<f64>() / list.len() as f64)
}

fn add(a: V3, b: V3) -> V3 {
    [0, 1, 2].map(|k| a[k] + b[k])
}

fn sub(a: V3, b: V3) -> V3 {
    [0, 1, 2].map(|k| a[k] - b[k])
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(v: V3) -> V3 {
    let long = dot(v, v).sqrt();
    v.map(|c| if long == 0.0 { c } else { c / long })
}

/// `v` turned by the turn that takes the unit way `a` onto the unit way `b`.
fn turn(v: V3, a: V3, b: V3) -> V3 {
    let round = cross(a, b);
    let (sine, cosine) = (dot(round, round).sqrt(), dot(a, b));
    if sine < 1e-9 {
        return v;
    }
    let round = round.map(|c| c / sine);
    let (aside, ahead) = (cross(round, v), dot(round, v));
    [0, 1, 2].map(|k| v[k] * cosine + aside[k] * sine + round[k] * ahead * (1.0 - cosine))
}

/// The system's own sha256 sum, for the tests: the Mac's shasum, on Windows the one that comes with Git.
#[cfg(test)]
pub const SHA256: (&str, &[&str]) = if cfg!(windows) { ("sha256sum", &[]) } else { ("/usr/bin/shasum", &["-a", "256"]) };

#[cfg(test)]
mod tests {
    use super::*;

    /// The sha256 of `bytes`, by the system's own shasum.
    fn sum(bytes: &[u8]) -> String {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut c = Command::new(SHA256.0).args(SHA256.1).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        c.stdin.take().unwrap().write_all(bytes).unwrap();
        let out = c.wait_with_output().unwrap();
        String::from_utf8(out.stdout).unwrap().split(' ').next().unwrap().to_string()
    }

    /// Both designs made from a prepared game are the owner's: the model's text byte for byte the file SH Studio writes,
    /// the picture texel for texel (the sums of the files the app carried until Version 1.5).
    #[test]
    #[ignore = "reads a prepared game: REMASTER_DATA=<folder>"]
    fn both_designs_are_the_owners() {
        let data = std::path::PathBuf::from(std::env::var_os("REMASTER_DATA").expect("REMASTER_DATA names a prepared game"));
        for (made, model, picture) in [
            (include_str!("../inside/on-harry/flashlight-1-game/made.txt"), "f29db4d450638b570407f433f92bd3285e9b90e27e5929edda709755dead82d9", "01aa123726bcca2c34a7d47b81291046d3aa2f67c99a0f4b823aed44b058af87"),
            (include_str!("../inside/on-harry/radio-1-game/made.txt"), "ac63e8f8f8f6a7c0cb6d74d1e970936dd641f2fe92621bf5565ab8bbfda34c41", "5dca98a11b5a776ab3b0f03748225d74b1dd7a674e0d588ec7caf8232ca6e63f"),
        ] {
            let (text, px) = make(&data, made).unwrap();
            assert_eq!(sum(text.as_bytes()), model, "{made}");
            assert_eq!((px.w, px.h, sum(px.px.as_flattened()).as_str()), (64, 64, picture), "{made}");
        }
    }

    /// An item that is not one of the two, or a prepared game that is not there: an error, never a panic.
    #[test]
    fn what_cannot_be_made_is_said() {
        assert_eq!(make(Path::new("/none"), "item = lamp\nmodel = x\n").unwrap_err(), "made.txt: no item lamp");
        assert!(make(Path::new("/none"), "# item = radio\nmodel = x\n").unwrap_err().contains("no item"));
        assert!(make(Path::new("/none"), "item = radio\nmodel = x\n").unwrap_err().starts_with("ITEM-UNQE1.0: "));
    }
}
