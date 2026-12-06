// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Each place's ambient sound (decision SOUND3D): as a map loads, its ambience's sound bank loaded when it is other than
//! the one loaded, every sound cut first; in Old Silent Hill's streets the story picks which (translation
//! audio/music.rs:39, :198-216).

use engine::Services;

use crate::World;
use crate::sound::requests;

/// The map whose ambience follows the story (Old Silent Hill's streets), its two ambiences, the story flags that pick
/// the second.
const OLD_TOWN: i32 = 10;
const OLD_TOWN_AMBIENCE: i32 = 4;
const OLD_TOWN_LATER_AMBIENCE: i32 = 11;
const OLD_TOWN_FLAGS: [usize; 2] = [133, 181];

/// The control request cutting every sound.
const CUT_ALL: i32 = 17;

/// The ambience of the map being entered: the map's own (`Requests::map_ambience`), or in Old Silent Hill's streets
/// the one the story picks.
pub fn place_ambience(w: &World) -> i32 {
    if w.save.map != OLD_TOWN {
        return w.sound.requests.map_ambience;
    }
    let later = OLD_TOWN_FLAGS.iter().any(|&f| w.save.story_flags.get(f).copied().unwrap_or(false));
    if later { OLD_TOWN_LATER_AMBIENCE } else { OLD_TOWN_AMBIENCE }
}

/// One step of starting the map's ambience (`Requests::map_ambience`) while a map loads, in the game state's second
/// step counter: in Old Silent Hill's streets the story's ambience written as the map's; if it is new, every sound
/// cut, then its bank loaded. -1 while the sound is busy or files are still coming, 1 for a step done, 0 when there is
/// nothing (more) to do.
pub fn start(w: &mut World, services: &mut Services<'_>) -> i32 {
    if !requests::idle(w) || w.files.length() > 0 {
        return -1;
    }
    match w.states.steps[1] {
        0 => {
            w.sound.requests.map_ambience = place_ambience(w);
            if requests::is_new_ambience(w, w.sound.requests.map_ambience as i8 as i32) {
                requests::request(w, services, CUT_ALL);
                w.states.steps[1] = w.states.steps[1].wrapping_add(1);
                return 1;
            }
            0
        }
        1 => {
            requests::load_ambience(w, services, w.sound.requests.map_ambience as i8 as i32);
            w.states.steps[1] = w.states.steps[1].wrapping_add(1);
            1
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In Old Silent Hill's streets the ambience is 4, or 11 once flag 133 or 181 is set; elsewhere the map's own.
    #[test]
    fn the_story_picks_old_towns_ambience() {
        let mut w = World::default();
        w.save.map = 0;
        w.sound.requests.map_ambience = 2;
        assert_eq!(place_ambience(&w), 2);
        w.save.map = 10;
        w.save.story_flags = vec![false; 200];
        assert_eq!(place_ambience(&w), 4);
        w.save.story_flags[181] = true;
        assert_eq!(place_ambience(&w), 11);
    }

    /// In Old Silent Hill's streets, step 0 writes the story's ambience (11 with flag 133) into the map's ambience,
    /// and it being new cuts every sound (request 17) before its bank loads.
    #[test]
    fn start_writes_old_towns_ambience() {
        let mut pace = engine::pace::Pace::new();
        let mut loads = engine::loads::Loads::new(std::path::Path::new("/nonexistent"));
        let mut canvas = engine::draw2d::Canvas::new(crate::FIRST_SCREEN);
        let mut textures = engine::draw2d::Textures::new();
        let mut settings = engine::settings::Settings::open(std::path::Path::new("/nonexistent/settings.txt"));
        let mut saves = engine::save_files::Saves::none();
        let mut scene = engine::scene::Frame::default();
        let mut s = Services { pace: &mut pace, loads: &mut loads, canvas: &mut canvas, textures: &mut textures, scene: &mut scene, mixer: None, settings: &mut settings, saves: &mut saves };
        let mut w = World::default();
        w.save.map = 10;
        w.save.story_flags = vec![false; 200];
        w.save.story_flags[133] = true;
        w.sound.requests.map_ambience = 2;
        assert_eq!(start(&mut w, &mut s), 1);
        assert_eq!(w.sound.requests.map_ambience, 11);
        assert_eq!(w.states.steps[1], 1);
    }
}
