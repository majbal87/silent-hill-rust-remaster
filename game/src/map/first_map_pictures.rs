// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Every 3D picture the game can ask for during the first map (map0_s00) is in a folder converted from the player's
//! disc (`SH_CONVERTED`): the pictures of the map kind's global library, the items' library and every chunk of the
//! map kind's grid (palette 0), of the characters' libraries the map loads (Harry, Cheryl, the grey children and the
//! map's spawn groups' kinds, each in every palette it is drawn with), and the effects' (the glow, the flame, the
//! blood and its shape, the snow and the rain by depth band, the flies and the bugs). Each is a whole picture
//! (`pictures3d::is_in`) holding every layer the libraries' parts draw it with. Also prints how many pictures the game
//! asks through its file queue for the map. Skipped, with a message, when `SH_CONVERTED` names no converted folder.

use std::path::PathBuf;

use engine::assets::Picture;
use engine::named::read_record;

use crate::GameData;
use crate::records::chunks::{Chunk, grid_place};
use crate::records::models::Models;
use crate::records::pictures3d::{
    self, BLOOD, BLOOD_SHAPE, BUGS, FLAME, FLIES, GLOW, INDEX, Pictures3d, RAIN_BANDS, RAIN_FAR, SNOW_BANDS, SNOW_FAR, SNOW_NEAR,
};

/// The first map.
const FIRST_MAP: &str = "map0_s00";

/// The items' model library's file (screens/logos.rs).
const ITEM_MODELS_FILE: usize = 197;

/// The converted folder named by `SH_CONVERTED`, if it holds a whole conversion.
fn converted() -> Option<PathBuf> {
    let Some(dir) = std::env::var_os("SH_CONVERTED").map(PathBuf::from) else {
        eprintln!("skipped: no converted data (set SH_CONVERTED to a folder the disc reader converted)");
        return None;
    };
    if !dir.join("converted.txt").is_file() {
        eprintln!("skipped: {} holds no whole conversion (no converted.txt)", dir.display());
        return None;
    }
    Some(dir)
}

/// The record name (no kind) of the model library in file `file`.
fn library(data: &GameData, file: usize) -> Option<String> {
    data.files.get(file).map(|f| format!("{}-{}", f.folder, f.name))
}

/// Adds the names not in `all` yet, in order.
fn add(all: &mut Vec<String>, names: Vec<String>) {
    for n in names {
        if !all.contains(&n) {
            all.push(n);
        }
    }
}

#[test]
fn every_picture_of_the_first_map_is_converted() {
    let Some(dir) = converted() else { return };
    let dir = dir.as_path();
    let data = GameData::read(dir).expect("the converted tables");
    let index: Pictures3d = read_record(dir, INDEX).expect("the picture index");
    let map = data.maps.map(FIRST_MAP).expect("the first map");
    let kind = data.maps.kinds.get(map.kind as usize).expect("the first map's kind");

    // The map's libraries: its kind's global one, the items', every chunk of its grid in the file table's order and
    // the chunk the map's script puts on the grid (the nightmare's ground).
    let mut libraries: Vec<(String, Models)> = Vec::new();
    let read_models = |name: &str| read_record::<Models>(dir, name).unwrap_or_else(|e| panic!("models/{name}: {e}"));
    for file in [usize::try_from(kind.chunk_models_file).ok(), Some(ITEM_MODELS_FILE)].into_iter().flatten() {
        let name = library(&data, file).unwrap();
        libraries.push((name.clone(), read_models(&name)));
    }
    let nightmare = data.files.get(crate::maps::map0_s00::NIGHTMARE_GROUND as usize).expect("the nightmare's ground");
    let chunks = data.files.iter().filter(|f| f.kind == "IPD" && grid_place(&f.name, &kind.tag).is_some());
    let mut chunk_files: Vec<_> = chunks.collect();
    if !chunk_files.iter().any(|f| f.name == nightmare.name) {
        chunk_files.push(nightmare);
    }
    for f in chunk_files {
        let chunk: Chunk = read_record(dir, &f.name).unwrap_or_else(|e| panic!("chunks/{}: {e}", f.name));
        libraries.push((f.name.clone(), chunk.library));
    }
    let mut map_names = Vec::new();
    for (_, models) in &libraries {
        add(&mut map_names, super::chunks::picture_names(models, &index));
    }

    // The characters' libraries the map loads.
    let mut kinds = vec![crate::chars::HARRY, crate::chars::CHERYL, crate::maps::map0_s00::GREY_CHILD];
    kinds.extend(map.group_kinds.iter().map(|&k| k as i32).filter(|&k| k != crate::chars::NONE));
    kinds.dedup();
    let mut character_names = Vec::new();
    for k in &kinds {
        let info = data.tables3d.characters.get(*k as usize).unwrap_or_else(|| panic!("kind {k}"));
        let Some(name) = usize::try_from(info.model_file).ok().and_then(|f| library(&data, f)) else { continue };
        let models = read_models(&name);
        add(&mut character_names, crate::chars::picture_names(&models, &index));
        libraries.push((name, models));
    }

    // The effects' pictures: asked through the file queue (the glow, the flame, the blood) or by the engine by name
    // (the snow, the rain, the flies and the bugs).
    let queued_effects: Vec<&str> = [GLOW, FLAME].into_iter().chain(BLOOD).chain([BLOOD_SHAPE]).collect();
    let named_effects: Vec<&str> =
        [SNOW_NEAR, SNOW_FAR, RAIN_FAR, FLIES, BUGS].into_iter().chain(SNOW_BANDS).chain(RAIN_BANDS).collect();

    // The file queue's picture requests for the map: the index (asked by the map's pictures and by the characters'),
    // each picture name once per asker, the effects'.
    let requests = 2 + map_names.len() + character_names.len() + queued_effects.len();
    eprintln!(
        "{FIRST_MAP}: {} libraries; picture requests through the file queue: {requests} (map {}, characters {}, effects {}, \
         index 2)",
        libraries.len(),
        map_names.len(),
        character_names.len(),
        queued_effects.len()
    );

    let mut missing = Vec::new();
    let mut pictures = std::collections::HashMap::new();
    let all = map_names.iter().chain(&character_names).map(String::as_str).chain(queued_effects).chain(named_effects);
    for name in all {
        match read_record::<Picture>(dir, name) {
            Ok(p) if pictures3d::is_in(&p) => {
                pictures.insert(name.to_string(), p);
            }
            Ok(_) => missing.push(format!("{name} (not whole)")),
            Err(e) => missing.push(format!("{name} ({e})")),
        }
    }
    assert!(missing.is_empty(), "{} pictures of {FIRST_MAP} not converted: {missing:?}", missing.len());

    // Every part's layer (its colour row) is one of its picture's layers.
    for (name, models) in &libraries {
        for prim in models.models.iter().flat_map(|m| &m.meshes).flat_map(|m| &m.primitives) {
            let Some(entry) = prim.material.and_then(|m| models.materials.get(m as usize)).and_then(|m| index.of_material(&m.name))
            else {
                continue;
            };
            let p = &pictures[&entry.name];
            assert!(prim.colours < p.layers, "{name}: colour row {} of {} ({} layers)", prim.colours, entry.name, p.layers);
        }
    }
}
