// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! A save's places by name: where it was saved, as the save screen names it (the game's own list of the places'
//! names), and the map it was saved on, by the game's own map names in the order the save numbers them.
//!
//! Fixed numbers here, who decided them: the 25 places (0 anywhere, 1 the café ... 24 Next Fear) and the 43 maps
//! (map0_s00 is 0 ... map7_s03 is 42) are the game's own lists. A number past either is shown by its number.

/// The save screen's places, by the save's `location` (the game's names; it writes a space as `_`).
pub const PLACES: [&str; 25] = [
    "Anywhere",
    "Cafe",
    "Bus",
    "Store",
    "Infirmary",
    "Doghouse",
    "Gordon",
    "Church",
    "Garage",
    "Police",
    "Reception",
    "Room 302",
    "Director's",
    "Jewelry shop",
    "Pool hall",
    "Antique shop",
    "Theme park",
    "Boat",
    "Bridge",
    "Motel",
    "Lighthouse",
    "Sewer",
    "Nowhere",
    "Child's room",
    "Next fear",
];

/// The game's maps, by the save's `map`: each area's parts in order (the old town's start 3, the school 7, the town 5,
/// the hospital 7, the other world's town 7, the sewer and the resort 4, the lake 6, Nowhere 4).
pub const MAP_NAMES: [&str; 43] = [
    "map0_s00", "map0_s01", "map0_s02", //
    "map1_s00", "map1_s01", "map1_s02", "map1_s03", "map1_s04", "map1_s05", "map1_s06", //
    "map2_s00", "map2_s01", "map2_s02", "map2_s03", "map2_s04", //
    "map3_s00", "map3_s01", "map3_s02", "map3_s03", "map3_s04", "map3_s05", "map3_s06", //
    "map4_s00", "map4_s01", "map4_s02", "map4_s03", "map4_s04", "map4_s05", "map4_s06", //
    "map5_s00", "map5_s01", "map5_s02", "map5_s03", //
    "map6_s00", "map6_s01", "map6_s02", "map6_s03", "map6_s04", "map6_s05", //
    "map7_s00", "map7_s01", "map7_s02", "map7_s03",
];

/// The save screen's name for place `location`, or its number.
pub fn place_name(location: i8) -> String {
    usize::try_from(location).ok().and_then(|i| PLACES.get(i)).map_or_else(|| format!("place {location}"), |n| n.to_string())
}

/// The game's name for map `map`, or its number.
pub fn map_name(map: i32) -> String {
    usize::try_from(map).ok().and_then(|i| MAP_NAMES.get(i)).map_or_else(|| format!("map {map}"), |n| n.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names the game's own code knows by number: map0_s00 is 0, map6_s04 37; the café 1, Next Fear 24.
    #[test]
    fn names_by_number() {
        assert_eq!(map_name(0), "map0_s00");
        assert_eq!(map_name(37), "map6_s04");
        assert_eq!(map_name(42), "map7_s03");
        assert_eq!(map_name(43), "map 43");
        assert_eq!(map_name(-1), "map -1");
        assert_eq!(place_name(1), "Cafe");
        assert_eq!(place_name(24), "Next fear");
        assert_eq!(place_name(25), "place 25");
    }
}
