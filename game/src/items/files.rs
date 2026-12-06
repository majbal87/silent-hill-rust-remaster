// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The items' picture files the game reads as a map is entered (its own rule, Version 1's items/files.rs): the common
//! items' picture once, then, after the queue is empty, the second items' picture once and the map's item set's picture
//! (a set's replaces another set's). Each is read through the file queue where the game reads it, so its steps are the
//! game's; the pictures are drawn from our own records by their names (the items' meshes name
//! them by their files).
//!
//! The item models are read through the queue too, where the game reads them: a map's item set's models as the
//! inventory loads (Version 1's game_states.rs:192, and as the paper map closes back to it), the model of the item
//! picked up as its event reads it (event/items.rs:44). Each is a file of the items' folder our disc reader makes meshes
//! of (`ITEM-<file>.<model>`, items/view.rs `model_of_file`); the read names its first, and the drawing reads every mesh
//! of that file with it (files::drawn_with_their_files).
//!
//! The files are the game's own numbers in the file table: the common items' picture, the first set picture (a set's is
//! that and its texture's number), the second items' picture, the first set's models (a set's is that and its number).

use engine::Services;
use engine::scene::PictureName;

use crate::World;

const COMMON_FILE: i32 = 1505;
const FIRST_SET_FILE: i32 = 1507;
const SECOND_FILE: i32 = 1514;
const FIRST_SET_MODELS_FILE: i32 = 1489;
/// Which are read (`Items::files_read`): bit 0 the common picture, bit 7 the second; a set's texture n its bit n.
const COMMON_READ: u8 = 1;
const SECOND_READ: u8 = 0x80;
/// The set pictures' textures: set 1's is 2, set 2's 1, set n's from 3 n.
const SET_TEXTURES: std::ops::RangeInclusive<u32> = 1..=6;

/// Map `map`'s item set (none for the maps without one).
fn item_set(map: i32) -> Option<u32> {
    match map {
        0 => Some(0),
        1 | 2 | 9..=12 | 14 | 22..=25 | 27 => Some(1),
        3..=6 | 8 => Some(2),
        15..=21 | 26 => Some(3),
        29..=37 => Some(4),
        39 | 40 => Some(5),
        41 | 42 => Some(6),
        _ => None,
    }
}

/// File `file`'s picture by our record name.
fn picture_name(w: &World, file: i32) -> Option<PictureName> {
    usize::try_from(file).ok().and_then(|n| w.data.files.get(n)).map(|f| PictureName::new(&format!("pictures3d/{}", f.name)))
}

/// File `file`'s picture read through the queue.
fn read(w: &mut World, s: &mut Services<'_>, file: i32) {
    let Some(name) = picture_name(w, file) else {
        return;
    };
    w.files.read::<engine::assets::Picture>(s.loads, name.as_str());
}

/// The common items' picture read unless it is.
pub fn read_common_picture(w: &mut World, s: &mut Services<'_>) {
    if w.items.files_read & COMMON_READ != 0 {
        return;
    }
    read(w, s, COMMON_FILE);
    w.items.files_read |= COMMON_READ;
}

/// The second items' picture read unless it is, then map `map`'s item set's unless it is (set 1's is texture 2, set
/// 2's texture 1, set n's from 3 texture n; set 0 has none): it replaces another set's.
pub fn read_map_item_pictures(w: &mut World, s: &mut Services<'_>, map: i32) {
    if w.items.files_read & SECOND_READ == 0 {
        read(w, s, SECOND_FILE);
        w.items.files_read |= SECOND_READ;
    }
    let texture = match item_set(map) {
        None | Some(0) => return,
        Some(1) => 2,
        Some(2) => 1,
        Some(n) => n,
    };
    let bit = 1u8 << texture;
    if w.items.files_read & bit == 0 {
        read(w, s, FIRST_SET_FILE + texture as i32);
        w.items.files_read = w.items.files_read & (COMMON_READ | SECOND_READ) | bit;
    }
}

/// The set pictures (textures 1 to 6) as the item view draws them: each is read to the same place, so whatever draws
/// from a set's picture draws the set picture read there last (a picked-up model held by several sets is written
/// with one set's picture: convert/src/items.rs). Each other set's picture drawn as that one; none before one is read.
pub fn set_pictures_drawn_as(w: &World) -> Vec<(PictureName, PictureName)> {
    let Some(now) = SET_TEXTURES.find(|&n| w.items.files_read & (1 << n) != 0) else {
        return Vec::new();
    };
    let Some(to) = picture_name(w, FIRST_SET_FILE + now as i32) else {
        return Vec::new();
    };
    SET_TEXTURES.filter(|&n| n != now).filter_map(|n| picture_name(w, FIRST_SET_FILE + n as i32)).map(|from| (from, to.clone())).collect()
}

/// Item model file `file` read through the queue (its meshes are drawn from our own records by their names).
fn read_models(w: &mut World, s: &mut Services<'_>, file: i32) {
    let first = crate::items::view::model_of_file(w, file, 0);
    w.files.read::<engine::assets::Mesh>(s.loads, first.as_str());
}

/// Map `map`'s item set's models read (the items' folder's `IT_00n` model file); nothing for a map without a set
/// (items/files.rs `read_map_item_models`).
pub fn read_map_item_models(w: &mut World, s: &mut Services<'_>, map: i32) {
    if let Some(set) = item_set(map) {
        read_models(w, s, FIRST_SET_MODELS_FILE + set as i32);
    }
}

/// The model of `item` picked up read (its `UNQxx` file: picked_up.rs `model_file`; items/files.rs
/// `read_picked_up_model`).
pub fn read_picked_up_model(w: &mut World, s: &mut Services<'_>, item: u8) {
    read_models(w, s, crate::items::picked_up::model_file(item));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sets: map 0 set 0 (no picture), the town's set 1 reads texture 2, set 2 texture 1, set 4 texture 4.
    #[test]
    fn item_sets() {
        assert_eq!(item_set(0), Some(0));
        assert_eq!(item_set(1), Some(1));
        assert_eq!(item_set(3), Some(2));
        assert_eq!(item_set(30), Some(4));
        assert_eq!(item_set(7), None);
    }

    /// Before a set picture is read nothing is drawn otherwise; with the hospital's (set 3, texture 3) read, every other
    /// set's picture is drawn as it.
    #[test]
    fn set_pictures_drawn_as_the_one_read() {
        use std::sync::Arc;
        let mut files = vec![crate::data::FileInfo::default(); 1515];
        for n in 1..=6 {
            files[(FIRST_SET_FILE + n) as usize] = crate::data::FileInfo { folder: "ITEM".into(), name: format!("TIM0{n}"), ..Default::default() };
        }
        let mut w = World::new(Arc::new(crate::GameData { files, ..crate::GameData::default() }));
        w.items.files_read = COMMON_READ | SECOND_READ;
        assert!(set_pictures_drawn_as(&w).is_empty());
        w.items.files_read |= 1 << 3;
        let pairs: Vec<(String, String)> = set_pictures_drawn_as(&w).iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        let want: Vec<(String, String)> = [1, 2, 4, 5, 6].iter().map(|n| (format!("pictures3d/TIM0{n}"), "pictures3d/TIM03".to_string())).collect();
        assert_eq!(pairs, want);
    }
}
