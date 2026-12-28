// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The designs of Harry's flashlight and radio the owner picked in SH Studio, read from the app's folder at the start
//! (a feature he asked for: game/src/chars/on_harry.rs). SH Studio's Save writes the picks into the settings
//! (`on_harry.<item>` lines, the design's folder named first) and copies each picked design's folder into
//! `on-harry/<design>/` here: item.txt, mesh.obj, placements.txt and picture.png. Only the folders the settings name are
//! read; one that cannot be read is said and left out (that item is not drawn). A design not in the folder is the app's
//! own when it carries one (inside.rs: the owner's picks). The app's own have no mesh.obj and picture.png: those two are
//! the game's flashlight and radio, so they are made here, the same, from the player's prepared game (`made.txt` names
//! the item: on_harry_made.rs).

use std::path::{Component, Path};

use engine::settings::Settings;
use game::chars::on_harry::{DesignFiles, Rgba};

/// The designs the settings' `on_harry.` lines name, read from `folder` (the app's own made from the game prepared under
/// `data`).
pub fn read(settings: &Settings, folder: &Path, data: &Path) -> Vec<DesignFiles> {
    let mut out: Vec<DesignFiles> = Vec::new();
    for (key, line) in settings.under("on_harry.") {
        let id = line.split('|').next().unwrap_or("").trim();
        if !plain(id) || out.iter().any(|d| d.id == id) {
            continue;
        }
        match design(&crate::inside::or_carried(folder.join(id), &format!("on-harry/{id}")), id, data) {
            Ok(d) => out.push(d),
            Err(e) => eprintln!("[on harry] {key}: {e}: not drawn"),
        }
    }
    out
}

/// Whether `id` is a folder's name and nothing more: no path, no drive and no other computer (`\\?\UNC\pc\share` is one
/// part of a path too), whoever wrote the settings.
fn plain(id: &str) -> bool {
    let mut parts = Path::new(id).components();
    matches!((parts.next(), parts.next()), (Some(Component::Normal(_)), None)) && !id.starts_with('.')
}

fn design(dir: &Path, id: &str, data: &Path) -> Result<DesignFiles, String> {
    let text = |f: &str| std::fs::read_to_string(dir.join(f)).map_err(|e| format!("{}: {e}", dir.join(f).display()));
    let (mesh, picture) = match text("made.txt") {
        Ok(made) if !dir.join("mesh.obj").exists() => crate::on_harry_made::make(data, &made)?,
        _ => (text("mesh.obj")?, png(&dir.join("picture.png"))?),
    };
    Ok(DesignFiles { id: id.to_string(), item: text("item.txt")?, mesh, placements: text("placements.txt")?, picture })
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A design is a folder's name; what names any other place is none.
    #[test]
    fn a_design_is_a_plain_name() {
        for id in ["flashlight-1-game", "radio-1-game", "My lamp (2)"] {
            assert!(plain(id), "{id}");
        }
        for id in ["", ".", "..", ".hidden", "../lamp", "a/b", "/lamp", "//pc/share", "//pc/share/lamp"] {
            assert!(!plain(id), "{id}");
        }
        #[cfg(windows)]
        for id in ["C:", "C:lamp", "C:\\lamp", "a\\b", "\\lamp", "\\\\pc\\share", "\\\\?\\UNC\\pc\\share", "\\\\?\\C:", "\\\\.\\pipe"] {
            assert!(!plain(id), "{id}");
        }
    }
}
