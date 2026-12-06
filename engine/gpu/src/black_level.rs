// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Black Level, Version 1's (the owner's word, Nov 15; docs/notes/black-level.md): the final pass takes the grey the
//! picture carries back to black, only the greys, and sets its colours by COLOR (output.wgsl `black_level`). Which grey:
//! - the world drawn with the Brightness Level's grey laid: that grey, as the screen shows it (24 at Level 3);
//! - the world drawn with no grey laid (a lit place): a fixed amount (Black Level in Lit Places), in the town's streets
//!   (`Frame::streets`) with the fog left as drawn;
//! - a place the game darkens little by little (its grey climbing as Harry walks, the opening's second alley): the lit
//!   place's amount and its fog left as drawn give way to the game's grey by how dark the game has made it (`dark`),
//!   never all at once at the grey's first value;
//! - the last picture shown again with no world of its own (a fade into a menu or through a door): what that picture had;
//! - anything else (menus, movies, the item screens): none, COLOR alone.
//!
//! COLOR is the game's Brightness Level's. The settings and their keys in the app's settings file: engine::black_level
//! (the game's Brightness screen changes them while it plays; the renderer takes them with each picture).

use engine::scene::Frame;

pub use engine::black_level::{BlackLevel, COLOUR_BY_LEVEL, COLOUR_RANGE, LIT_AMOUNT, LIT_AMOUNT_MAX};

/// The bytes of the numbers the final pass reads (output.wgsl `BlackLevel`).
pub(crate) const NUMBERS_BYTES: usize = 32;

/// What a picture shown carries for Black Level: the grey in it (a byte as the screen shows it), how much of its fog is
/// left as drawn (1 all, 0 none), and the fog's colour (bytes, 0 with no fog). A picture the game shows again (the whole
/// picture last shown drawn again: its fades into a menu or through a door, `Frame::blur`) carries what that picture
/// carried, as Version 1 takes a copied picture's grey from its source: the look stays the same from the picture through
/// its fade.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Shown {
    pub grey: f32,
    pub fog_kept: f32,
    pub fog: [f32; 3],
}

/// What the final pass takes from a picture with Black Level's settings (engine::black_level).
pub(crate) trait OnPicture {
    /// The grey taken from `frame`'s own world, a byte as the screen shows it, and how much of the fog is left as drawn,
    /// with the game's Brightness Level `level`.
    fn grey_of(&self, frame: &Frame, level: u8) -> (f32, f32);
    /// What `frame`'s picture carries, `last` what the picture shown before it carried: its own world's; with no world
    /// of its own and the last picture shown again, the last picture's; else none.
    fn shown(&self, frame: &Frame, last: Shown, level: u8) -> Shown;
    /// The final pass's numbers for a picture carrying `shown`, with the game's Brightness Level `level` (output.wgsl
    /// `BlackLevel`), HDR in use or not (`hdr`: COLOR's base, engine::black_level `colour`).
    fn numbers(&self, shown: Shown, level: u8, hdr: bool) -> [u8; NUMBERS_BYTES];
}

impl OnPicture for BlackLevel {
    fn grey_of(&self, frame: &Frame, level: u8) -> (f32, f32) {
        if !frame.screen_effects {
            return (0.0, 0.0);
        }
        let laid = (frame.environment.brightness.clamp(0.0, 1.0) * 255.0).round() as u8;
        // How much of a lit place this still is: 1 with no grey laid, 0 at the whole grey of the player's Level. The
        // game lays its place's darkness (a share of 4096) times 8 x Level + 4 (game environment `screen_brightness`),
        // and a place it darkens little by little climbs to it one value at a time (the opening's second alley: 0 to 14
        // as Harry walks it, Level 3's whole grey 28). Switched at the grey's first value, the lit place's amount and
        // its fog left as drawn went at one step of Harry's, the darks a few values lighter at once, and back as he
        // stepped back; the grey of 1 itself adds nothing the screen shows.
        let lit = if self.lit_places { 1.0 - (laid as f32 / dark_grey(level)).min(1.0) } else { 0.0 };
        let fog_kept = if frame.streets { lit } else { 0.0 };
        (grey_shown(laid) as f32 + self.lit_amount as f32 * lit, fog_kept)
    }

    fn shown(&self, frame: &Frame, last: Shown, level: u8) -> Shown {
        if !frame.screen_effects && frame.blur.is_some() {
            return last;
        }
        let (grey, fog_kept) = self.grey_of(frame, level);
        let fog = &frame.environment.fog;
        let on = (fog.on && fog.step > 0.0) as u8 as f32;
        Shown { grey, fog_kept, fog: fog.colour.map(|c| (c * 255.0 + 0.5).floor() * on) }
    }

    fn numbers(&self, shown: Shown, level: u8, hdr: bool) -> [u8; NUMBERS_BYTES] {
        let colour = self.colour(level, hdr);
        let fog = shown.fog;
        let values = [self.on as u8 as f32, shown.grey, colour as f32, shown.fog_kept, fog[0], fog[1], fog[2], 0.0];
        let mut bytes = [0; NUMBERS_BYTES];
        for (k, v) in values.iter().enumerate() {
            bytes[k * 4..k * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        bytes
    }
}

/// The grey the game lays (`laid`, 0-255) as the screen shows it: an added shape the game dithers keeps its value 4
/// lower, and the screen shows a whole value on Version 1's line (output.wgsl `laid`, `shown`): 0, 8, 16, 24, 33, 41,
/// 49, 57 for Levels 0-7.
pub fn grey_shown(laid: u8) -> u8 {
    let y = (laid as u32).saturating_sub(4).min(248);
    let run = y / 32;
    // y + run + (what is past 24 in its run) / 8, rounded, a half up.
    let past = (y - run * 32).saturating_sub(24);
    ((8 * (y + run) + past + 4) / 8) as u8
}

/// The grey the game lays over its darkest places at Brightness Level `level` (0-7): its whole darkness (4096) times
/// 8 x Level + 4, over 4096 (game environment `screen_brightness`): 4, 12, 20, 28, 36, 44, 52, 60.
fn dark_grey(level: u8) -> f32 {
    level.min(7) as f32 * 8.0 + 4.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_levels_greys_as_the_screen_shows_them() {
        // The game's grey at Level n: 4096 x (8 n + 4) >> 12.
        let shown: Vec<u8> = (0..8).map(|n| grey_shown(8 * n + 4)).collect();
        assert_eq!(shown, [0, 8, 16, 24, 33, 41, 49, 57]);
    }

    #[test]
    fn which_grey() {
        let b = BlackLevel::default();
        let mut frame = Frame::default();
        frame.environment.brightness = 28.0 / 255.0;
        assert_eq!(b.grey_of(&frame, 3), (0.0, 0.0), "no world drawn: a menu, a movie");
        frame.screen_effects = true;
        assert_eq!(b.grey_of(&frame, 3), (24.0, 0.0), "a dark place at Level 3");
        frame.environment.brightness = 0.0;
        assert_eq!(b.grey_of(&frame, 3), (LIT_AMOUNT as f32, 0.0), "a lit place indoors (the café)");
        frame.streets = true;
        assert_eq!(b.grey_of(&frame, 3), (LIT_AMOUNT as f32, 1.0), "the town's streets: the fog left as drawn");
        let off = BlackLevel { lit_places: false, ..b };
        assert_eq!(off.grey_of(&frame, 3), (0.0, 0.0));
    }

    /// A place the game darkens one value of its grey at a time (the opening's second alley) takes the lit place's
    /// amount and its fog left as drawn away as it darkens, never at once at the grey's first value: from no grey to
    /// the Level's whole grey every step of the game's moves the grey taken by little more than the screen's own step
    /// of it, and the fog left as drawn by one step's share; with Black Level in Lit Places off it is the game's grey
    /// alone.
    #[test]
    fn a_darkening_place_gives_way_little_by_little() {
        let b = BlackLevel::default();
        let mut frame = Frame { screen_effects: true, streets: true, ..Frame::default() };
        for level in 0..8u8 {
            let whole = dark_grey(level) as u8;
            let mut last = b.grey_of(&frame, level);
            assert_eq!(last, (LIT_AMOUNT as f32, 1.0));
            for laid in 1..=whole {
                frame.environment.brightness = laid as f32 / 255.0;
                let now = b.grey_of(&frame, level);
                let step = LIT_AMOUNT as f32 / dark_grey(level);
                let screens = (grey_shown(laid) - grey_shown(laid - 1)) as f32;
                assert!((now.0 - last.0).abs() <= screens + step + 1e-4, "Level {level}, grey {laid}: {last:?} to {now:?}");
                assert!((last.1 - now.1 - step / LIT_AMOUNT as f32).abs() < 1e-6, "Level {level}, grey {laid}");
                last = now;
            }
            assert_eq!(last, (grey_shown(whole) as f32, 0.0), "Level {level}: the whole grey, as before");
            frame.environment.brightness = 7.0 / 255.0;
            let alone = BlackLevel { lit_places: false, ..b }.grey_of(&frame, level);
            assert_eq!(alone, (grey_shown(7) as f32, 0.0), "Level {level}: no lit place");
            frame.environment.brightness = 0.0;
        }
    }

    /// The last picture shown again (a fade into a menu, through a door) keeps the look it had; a picture of its own
    /// with no world (the menu itself, a movie) has none.
    #[test]
    fn a_picture_shown_again_keeps_its_grey() {
        let b = BlackLevel::default();
        let mut play = Frame { screen_effects: true, ..Frame::default() };
        play.environment.brightness = 28.0 / 255.0;
        let shown = b.shown(&play, Shown::default(), 3);
        assert_eq!(shown.grey, 24.0);
        let fading = Frame { blur: Some(engine::scene::Blur { level: 127 }), ..Frame::default() };
        assert_eq!(b.shown(&fading, shown, 3), shown, "the fade: play's grey");
        assert_eq!(b.shown(&fading, b.shown(&fading, shown, 3), 3), shown, "step after step");
        assert_eq!(b.shown(&Frame::default(), shown, 3), Shown::default(), "the menu itself");
        let mut blurred_play = play.clone();
        blurred_play.blur = Some(engine::scene::Blur { level: 128 });
        blurred_play.environment.brightness = 12.0 / 255.0;
        assert_eq!(b.shown(&blurred_play, shown, 1).grey, 8.0, "a world drawn over the blur: its own grey");
    }
}
