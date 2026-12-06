// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The designs of Harry's flashlight and radio the owner picked in SH Studio, read from the app's folder at the start
//! (a feature he asked for: game/src/chars/on_harry.rs). SH Studio's Save writes the picks into the settings
//! (`on_harry.<item>` lines, the design's folder named first) and copies each picked design's folder into
//! `on-harry/<design>/` here: item.txt, mesh.obj, placements.txt and picture.png. Only the folders the settings name are
//! read; one that cannot be read is said and left out (that item is not drawn). A design not in the folder is the app's
//! own copy of it when it carries one (inside.rs: the owner's picks).

use std::path::Path;

use engine::settings::Settings;
use game::chars::on_harry::{DesignFiles, Rgba};

/// The designs the settings' `on_harry.` lines name, read from `folder`.
pub fn read(settings: &Settings, folder: &Path) -> Vec<DesignFiles> {
    let mut out: Vec<DesignFiles> = Vec::new();
    for (key, line) in settings.under("on_harry.") {
        let id = line.split('|').next().unwrap_or("").trim();
        let plain = !id.is_empty() && Path::new(id).components().count() == 1 && !id.starts_with('.');
        if !plain || out.iter().any(|d| d.id == id) {
            continue;
        }
        match design(&crate::inside::or_carried(folder.join(id), &format!("on-harry/{id}")), id) {
            Ok(d) => out.push(d),
            Err(e) => eprintln!("[on harry] {key}: {e}: not drawn"),
        }
    }
    out
}

fn design(dir: &Path, id: &str) -> Result<DesignFiles, String> {
    let text = |f: &str| std::fs::read_to_string(dir.join(f)).map_err(|e| format!("{}: {e}", dir.join(f).display()));
    Ok(DesignFiles { id: id.to_string(), item: text("item.txt")?, mesh: text("mesh.obj")?, placements: text("placements.txt")?, picture: png(&dir.join("picture.png"))? })
}

/// A PNG as RGBA (a palette's or grey's widened, its alpha kept: 0 a hole).
fn png(path: &Path) -> Result<Rgba, String> {
    let err = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let file = std::fs::File::open(path).map_err(|e| err(&e))?;
    let mut d = png::Decoder::new(std::io::BufReader::new(file));
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA);
    let mut r = d.read_info().map_err(|e| err(&e))?;
    let mut buf = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).map_err(|e| err(&e))?;
    let px = match info.color_type {
        png::ColorType::Rgba => buf[..info.buffer_size()].chunks_exact(4).map(|p| [p[0], p[1], p[2], p[3]]).collect(),
        png::ColorType::GrayscaleAlpha => buf[..info.buffer_size()].chunks_exact(2).map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        t => return Err(err(&format!("{t:?}: not a picture read here"))),
    };
    Ok(Rgba { w: info.width, h: info.height, px })
}
