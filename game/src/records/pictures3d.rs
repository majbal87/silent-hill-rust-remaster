// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The 3D scene's pictures, full colour, each named by what it is (decision PALETTE), no colour table anywhere. A
//! picture is one record, `engine::assets::Picture` (`pictures3d/<name>`): one per picture file and palette, a layer
//! per colour row the game can draw it with. The one naming rule, the disc reader's and the game's alike
//! (`in_palette`): `<name>` in palette 0, `<name>.p<palette>` past it. The colour row a part is drawn with is never a
//! name: it is the layer, chosen in the mesh's material (the model's data or the game's rule picks it). The game asks
//! for each picture once, whole, as the original read each picture file once with its colour rows inside it. A
//! material's picture (the map's and the items' model libraries' materials) is named by the material itself, listed
//! with it as its `material`; a character's by the character.
//!
//! Texels are RGBA8 row by row, layer after layer, alpha 0 Clear (never drawn), 128 SeeThrough (blended only in a
//! semi-transparent draw), 255 Solid (decision BLENDS), as part 1's pictures. A picture's texture places are the
//! game's own: the texels of the picture as its file holds it, from its top-left corner.

use engine::assets::Picture;
use engine::named::{Field, Named, Record, Visitor};

/// The snowflake nearest the camera (its depth, halved, under 64): drawn 4 pixels wide from the texels at u 3-7,
/// v 112-116.
pub const SNOW_NEAR: &str = "snow_near";
/// The snowflake from depth 256 on (halved): 1 pixel, from the texels at u 0-3, v 112-115.
pub const SNOW_FAR: &str = "snow_far";
/// The snowflakes between (halved depth 64 to 255): 3 pixels, from the texels at u 0-3, v 112-115; band `n` is the
/// halved depth >> 5, 2 to 7 (`snow_band`).
pub const SNOW_BANDS: [&str; 6] = ["snow_band_2", "snow_band_3", "snow_band_4", "snow_band_5", "snow_band_6", "snow_band_7"];
/// The rain away from the camera (its halved depth outside 64-255): the streak and the drop in water from the
/// texels at u 10-13, v 112-128, the splash ring from u 16-31, v 112-127.
pub const RAIN_FAR: &str = "rain_far";
/// The rain between (halved depth 64 to 255), the same texels; band `n` is the halved depth >> 5, 2 to 7
/// (`rain_band`).
pub const RAIN_BANDS: [&str; 6] = ["rain_band_2", "rain_band_3", "rain_band_4", "rain_band_5", "rain_band_6", "rain_band_7"];
/// The rain's colours of band 1 (halved depth 32 to 63, its file's pixel row 105), the same texels: the rain draws the
/// far picture there, the weapons' beams this one (`beam_picture`).
pub const RAIN_BAND_1: &str = "rain_band_1";
/// The lighter's flame: the whole picture (64 x 64).
pub const FLAME: &str = "flame";
/// The breaking glass: 16 cells of 16 x 16 texels.
pub const GLASS: &str = "glass";
/// The last fight's bolts: the picture in the colours each caster takes (the Incubus's, the Incubator's).
pub const BOSS_BOLTS: [&str; 2] = ["boss_bolts_0", "boss_bolts_1"];
/// The last fight's bursts' pieces: three rows of five frames (48 x 64 each), in each caster's colours.
pub const BOSS_PIECES: [&str; 2] = ["boss_pieces_0", "boss_pieces_1"];
/// The last fight's bursts' flash: eight frames (64 x 64 each), in each caster's colours.
pub const BOSS_FLASHES: [&str; 2] = ["boss_flash_0", "boss_flash_1"];
/// The school's water: the drops' picture (its file's colour row 0) and the sheets' (its colour row 1), the
/// game's texels within u 64-127, v 0-127.
pub const WATER_DROPS: &str = "water_drops";
pub const WATER_SHEET: &str = "water_sheet";
/// The fire: the flames' picture (its file's colour row 0, the embers' too) and the smoke's and the glints'
/// (its colour row 1).
pub const FIRE_FLAKES: &str = "fire_flakes";
pub const FIRE_SMOKE: &str = "fire_smoke";
/// The steam: the blood's picture in its colour row 4, its three puffs at u 224-255, v 160-255 (the game's own texels).
pub const STEAM: &str = "blood_4";
/// Gunfire's flash: the blood's picture in its colour row 3, its cell at u 224-255, v 128-159.
pub const GUNFIRE: &str = "gunfire";
/// Split Head's globs and splats: the blood's picture in its colour row 1 (32 x 32 cells).
pub const SLIME: &str = "slime";
/// The sewer's exit key's shimmer, from the three cells at u 224-255, v 160-255 (the game's own texels): its glints
/// the blood's picture in its colour row 0, its patch of water the same picture in its colour row 10.
pub const SHIMMER_GLINT: &str = "blood_0";
pub const SHIMMER_WATER: &str = "shimmer_water";
/// Split Head's strands: the picture file EF, four rows of 12 lines.
pub const STRANDS: &str = "strands";
/// The Twinfeeler's marks and cracks: its ground's picture (SPUM602F) through what the game adds and what it takes away of
/// its second colour row (each lighter colour than the eighth into the adding row, each darker into the taking away one).
pub const DIRT_ADD: &str = "dirt_add";
pub const DIRT_SUBTRACT: &str = "dirt_subtract";
/// The Twinfeeler's rubble: WARMTEST's picture through a ramp from clear to dark grey (64 x 128).
pub const DIRT_RUBBLE: &str = "dirt_rubble";
/// The hovering lights' glow (its file's one colour row).
pub const SHINE: &str = "shine";
/// The endings' effect's sprites: ELAST's picture and ELAST2's, each with its first colour row.
pub const ENDING_SPRITES: &str = "ending_sprites";
pub const ENDING_STREAKS: &str = "ending_streaks";
/// The drains' wave: the reflection's picture (its file's colour row 1), and the chunks' water (their material
/// DWAVE): a picture of the game's own making, baked one layer a step of the water's movement.
pub const WAVE_REFLECTION: &str = "wave_reflection";
pub const WAVE: &str = "DWAVE";
/// The steps the water's movement takes to come round: the wave's layers.
pub const WAVE_LAYERS: u32 = 128;
/// The cracking ground of the resort town's streets (map6_s00): the ground's picture, 768 x 256, a layer per colour row
/// (the five stages' rows).
pub const GROUND_CRACKS: &str = "ground_cracks";
/// The lighthouse's beam (map6_s02): the light's picture (256 x 256), and each next layer the one before blurred, as
/// the game blurs it when the lamp room is entered (`BEAM_LAYERS` in all).
pub const BEAM: &str = "beam";
pub const BEAM_LAYERS: u32 = 8;
/// The flies: four 16 x 16 frames at u 0, 16, 32, 48 and v 240-255.
pub const FLIES: &str = "flies";
/// The bugs: four 16 x 16 frames at u 64, 80, 96, 112 and v 240-255.
pub const BUGS: &str = "bugs";
/// The lamps' glow: the effects' picture in the colours the game draws every glow with; each kind of glow takes its
/// own texels of it (from the glows' tables), within u 0-63, v 128-191.
pub const GLOW: &str = "glow";
/// The boiler switch's light (map1_s00): the effects' picture in its colour row 6, the game's texels at u 0-63, v 0-63.
pub const SWITCH_GLOW: &str = "switch_glow";
/// The blood's drops and pools: the blood picture (32 x 32 cells) in each colour the game can give blood, by the
/// palette number its blood colour rule picks (0 red, 4, 5, 6, 7 and 9 the others; 5 the green option's).
pub const BLOOD: [&str; 6] = ["blood_0", "blood_4", "blood_5", "blood_6", "blood_7", "blood_9"];
/// The blood's shape: the blood picture in one see-through grey with Clear around it, drawn in each fogged blood
/// draw's own colour.
pub const BLOOD_SHAPE: &str = "blood_shape";
/// The palette numbers of `BLOOD`'s pictures, in its order.
pub const BLOOD_PALETTES: [i32; 6] = [0, 4, 5, 6, 7, 9];
/// The acid's blobs (the game's blood-and-acid picture file, one 64-texel blob a quarter): drawn added through
/// its first colour row, taken away through its second.
pub const ACID_ADD: &str = "acid_add";
pub const ACID_SUBTRACT: &str = "acid_subtract";
/// The room of screens' three pictures (map4_s03), each a layer per colour row of its file.
pub const SCREENS: [&str; 3] = ["screens_1", "screens_2", "screens_3"];
/// The characters' pictures, by the character (one per palette its file holds, a layer per colour row of it).
pub const HARRY: &str = "harry";
pub const CHERYL: &str = "cheryl";
pub const GREY_CHILD: &str = "grey_child";

/// The record listing every picture (`Pictures3d`).
pub const INDEX: &str = "index";

/// The snowflake's picture for depth band `band` (the halved depth >> 5: 2 to 7), if it is one.
pub fn snow_band(band: i32) -> Option<&'static str> {
    usize::try_from(band - 2).ok().and_then(|i| SNOW_BANDS.get(i)).copied()
}

/// The rain's picture for depth band `band` (the halved depth >> 5: 2 to 7), if it is one.
pub fn rain_band(band: i32) -> Option<&'static str> {
    usize::try_from(band - 2).ok().and_then(|i| RAIN_BANDS.get(i)).copied()
}

/// The weapons' beams' picture for band `band` (a beam's halved depth >> 5, 0 to 7): the rain's colour row 104 + `band`
/// (the far one's at 0), if it is one.
pub fn beam_picture(band: i32) -> Option<&'static str> {
    match band {
        0 => Some(RAIN_FAR),
        1 => Some(RAIN_BAND_1),
        _ => rain_band(band),
    }
}

/// The blood's picture for palette number `palette` (the game's blood colour rule's), if it is one.
pub fn blood(palette: i32) -> Option<&'static str> {
    BLOOD_PALETTES.iter().position(|&p| p == palette).map(|i| BLOOD[i])
}

/// The name of picture `name` in palette `palette`: `name` itself in palette 0, `name.p<palette>` past it. Every 3D
/// picture is written and asked for by this name; its colour rows are its layers.
pub fn in_palette(name: &str, palette: u32) -> String {
    if palette == 0 { name.to_string() } else { format!("{name}.p{palette}") }
}

/// Whether `p` is in: a picture with a width, a height, a layer and every layer's texels.
pub fn is_in(p: &Picture) -> bool {
    let size = p.width as usize * p.height as usize * 4 * p.layers as usize;
    size > 0 && p.texels.len() == size
}

/// One picture of the index: its name, the material of the models' data that it is the picture of (empty for an
/// effect's), how many colour rows one of its palettes has (each picture's layers) and how many palettes it has (its
/// pictures `in_palette(name, 0..palettes)`; 1 for every picture that is not a character's).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub material: String,
    pub rows: u32,
    pub palettes: u32,
}

impl Named for Entry {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.name.visit_field("name", v);
        self.material.visit_field("material", v);
        self.rows.visit_field("rows", v);
        self.palettes.visit_field("palettes", v);
    }
}

/// Every picture of the 3D scene (the record `INDEX`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pictures3d {
    pub pictures: Vec<Entry>,
}

impl Named for Pictures3d {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.pictures.visit_field("pictures", v);
    }
}

impl Record for Pictures3d {
    const KIND: &'static str = "pictures3d";
}

impl Pictures3d {
    /// The picture of the material named `material`.
    pub fn of_material(&self, material: &str) -> Option<&Entry> {
        self.pictures.iter().find(|e| e.material == material)
    }

    /// The picture named `name`.
    pub fn named(&self, name: &str) -> Option<&Entry> {
        self.pictures.iter().find(|e| e.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_whole_pictures() {
        assert_eq!(snow_band(1), None);
        assert_eq!(snow_band(2), Some("snow_band_2"));
        assert_eq!(snow_band(7), Some("snow_band_7"));
        assert_eq!(snow_band(8), None);
        assert_eq!(rain_band(1), None);
        assert_eq!(rain_band(2), Some("rain_band_2"));
        assert_eq!(rain_band(7), Some("rain_band_7"));
        assert_eq!(rain_band(8), None);
        assert_eq!([0, 1, 2, 7, 8, -1].map(beam_picture), [Some(RAIN_FAR), Some(RAIN_BAND_1), Some("rain_band_2"), Some("rain_band_7"), None, None]);
        assert_eq!(blood(0), Some("blood_0"));
        assert_eq!(blood(5), Some("blood_5"));
        assert_eq!(blood(9), Some("blood_9"));
        assert_eq!((blood(1), blood(2), blood(8)), (None, None, None));
        assert_eq!(in_palette(HARRY, 0), "harry");
        assert_eq!(in_palette("THR0001F", 0), "THR0001F");
        assert_eq!(in_palette(HARRY, 1), "harry.p1");
        assert_eq!(in_palette("bos2", 2), "bos2.p2");
        let whole = Picture { width: 2, height: 3, layers: 2, texels: vec![0; 2 * 3 * 4 * 2] };
        assert!(is_in(&whole));
        assert!(!is_in(&Picture { layers: 1, ..whole.clone() }), "a layer's texels short");
        assert!(!is_in(&Picture { width: 0, height: 3, layers: 2, texels: vec![] }), "no texels");
        assert!(!is_in(&Picture::default()));
    }
}
