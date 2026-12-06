// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The intro movie's state (Version 1 the same: reference/v1/native/src/fmv.rs:178-191): the intro, or its other cut
//! once an ending is reached, played by the one movie player (movie.rs: its wait for the file queue, its frames by their show times, its
//! end and its last picture's hold, its skip, the same as every movie's); on the frame it ends, the title, at the
//! default fade speed.

use engine::Services;

use super::movie;
use crate::records::movies::{INTRO, INTRO_AFTER_ENDING};
use crate::{GameState, World, states};

/// The extra option unlocked once an ending is reached: the intro's other cut plays.
const ENDING_REACHED: u8 = 1;
/// The title's fade speed after the intro (Q12 a second).
const TITLE_FADE_SPEED: i32 = 4096;

/// The intro's state, a call of the game's state function: the call that begins its movie, then the one on the frame
/// it ends.
pub(super) fn play_intro(w: &mut World, services: &mut Services<'_>) {
    if movie::play_movie(w, services, cut(w)) {
        states::set_game_state(w, GameState::MainMenu);
        w.fade.speed = TITLE_FADE_SPEED;
    }
}

/// The intro's record: its other cut's once an ending is reached.
fn cut(w: &World) -> &'static str {
    if w.options.extras_unlocked & ENDING_REACHED != 0 { INTRO_AFTER_ENDING } else { INTRO }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::movies::{MovieFrame, MoviePicture, MovieRecord};
    use engine::controller::{Buttons, PadFrame};
    use engine::draw2d::Shape;
    use engine::named::write_record;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    /// The intro's record of frames 1 to `last`, each 4 of the game's frames after the one before (15 a second),
    /// 320 x 208, its last picture held 5 frames, written with each frame's picture under a folder of the test's own.
    fn data(test: &str, last: u32) -> PathBuf {
        let data = std::env::temp_dir().join(format!("sh-intro-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let frames = (1..=last).map(|n| MovieFrame { number: n, show: 4 * (n - 1), width: 320, height: 208 });
        let mut record = MovieRecord { hold: 5, frames: frames.collect(), sound: Default::default() };
        write_record(&data, INTRO, &mut record).unwrap();
        let mut picture = MoviePicture { rgb: zstd::bulk::compress(&vec![40u8; 320 * 208 * 3], 3).unwrap() };
        for place in 0..last as usize {
            write_record(&data, &MoviePicture::name(INTRO, place), &mut picture).unwrap();
        }
        data
    }

    /// The game's own frame waits before a movie's stream starts.
    const W: u32 = movie::START_WAITS as u32;

    fn world() -> World {
        let mut w = World::new(Arc::new(crate::GameData::default()));
        w.states.game_state = GameState::MovieIntro;
        w.options.controls[2] = Buttons::START;
        // A fade running: the tick's end has a frame to wait for.
        w.fade.status = 7;
        w
    }

    /// The app's frames through the game's frame until the intro leaves for the title, its record `data`'s, START
    /// held from frame `press` on; the movie frame number taken at each frame, and the ticks run. Each frame's start
    /// waits for the loads asked before it, as the app's; each frame the movie plays is a movie screen with one
    /// picture.
    fn frames_played(w: &mut World, data: &Path, press: Option<u32>) -> (u32, Vec<u32>, u32) {
        let mut pace = engine::pace::Pace::counted();
        let mut loads = engine::loads::Loads::new(data);
        let mut canvas = engine::draw2d::Canvas::new(crate::FIRST_SCREEN);
        let mut textures = engine::draw2d::Textures::new();
        let mut settings = engine::settings::Settings::open(Path::new("/nonexistent/settings.txt"));
        let mut saves = engine::save_files::Saves::none();
        let mut scene = engine::scene::Frame::default();
        let mut s = Services { pace: &mut pace, loads: &mut loads, canvas: &mut canvas, textures: &mut textures, scene: &mut scene, mixer: None, settings: &mut settings, saves: &mut saves };
        let mut shown = Vec::new();
        for frame in 1..=1000 {
            s.pace.wait_frame();
            s.loads.settle();
            s.canvas.begin();
            let held = press.is_some_and(|p| frame >= p);
            let pad = PadFrame { buttons: if held { Buttons::START } else { Buttons::NONE }, ..PadFrame::default() };
            crate::frame::step(w, &mut s, &[pad]);
            shown.push(w.movie.frame);
            if w.states.game_state != GameState::MovieIntro {
                return (frame, shown, w.clock.ticks);
            }
            assert!(s.canvas.draws().iter().any(|d| d.kind == crate::fade::kinds::CLEAR), "the screen cleared at frame {frame}");
            let pictures = s.canvas.draws().iter().filter(|d| matches!(d.shape, Shape::Picture { .. })).count();
            assert_eq!(pictures, if w.movie.playing && w.movie.end != Some(movie::End::Cleared) { 1 } else { 0 }, "frame {frame}");
        }
        (1000, shown, w.clock.ticks)
    }

    /// The intro plays as a video by the one player, its whole loop one tick: begun on the first frame, the game's own
    /// waits (`W` frames), then its frame 1 shows; each frame from the frame its show time reaches (2 at
    /// the 4th after, ...); its last frame (26, at 100) taken at the 102nd frame, its picture held its 5 frames, the
    /// screen cleared, then the title at the default fade speed, in the frame the movie ends (the tick's rest).
    #[test]
    fn plays_its_frames_to_its_last() {
        let folder = data("last", 26);
        let mut w = world();
        let (frames, shown, ticks) = frames_played(&mut w, &folder, None);
        let w_ = W as usize;
        assert!(shown[..w_].iter().all(|&f| f == 0), "the game's own waits");
        assert_eq!(&shown[w_..w_ + 10], &[0, 1, 1, 1, 1, 2, 2, 2, 2, 3]);
        assert_eq!((shown[w_ + 100], shown[w_ + 101]), (25, 26));
        assert_eq!(frames, W + 102 + 5 + 2);
        assert_eq!(ticks, 1, "the whole intro one tick");
        let after = (w.states.game_state, w.fade.speed, w.movie.playing, screens_on(&w));
        assert_eq!(after, (GameState::MainMenu, 4096, false, false));
        assert!(w.movie.texture.is_none() && w.movie.pictures.is_none());
        let _ = std::fs::remove_dir_all(&folder);
    }

    fn screens_on(w: &World) -> bool {
        movie::on(w) || movie::ended(w)
    }

    /// Its other cut once an ending is reached; a movie not converted (no record) ends the intro on the frame its
    /// record would have come in.
    #[test]
    fn its_cut_and_no_record() {
        let mut w = world();
        assert_eq!(cut(&w), INTRO);
        w.options.extras_unlocked = 1;
        assert_eq!(cut(&w), INTRO_AFTER_ENDING);
        let mut w = world();
        assert_eq!(frames_played(&mut w, Path::new("/nonexistent"), None).0, W + 2);
        assert_eq!(w.states.game_state, GameState::MainMenu);
    }

    /// START (the skip action) held from frame `p`, at each of the 4 frames of frame 8's span (the 30th to the 33rd
    /// after the game's own waits) and at the 34th (frame 9's show time): read in frame p, where the movie stops (sound off, no hold) with no
    /// picture shown after it; at p + 1 the screen is cleared; at p + 2 the title at the default fade speed, the same
    /// rules as every movie; another button does not end it.
    #[test]
    fn ends_on_start() {
        let folder = data("start", 26);
        for press in W + 30..=W + 34 {
            let mut w = world();
            let (frames, shown, _) = frames_played(&mut w, &folder, Some(press));
            assert_eq!(frames, press + 2, "press {press}");
            let at_press = shown[press as usize - 1];
            assert_eq!(at_press, if press == W + 34 { 9 } else { 8 }, "press {press}");
            assert!(shown[press as usize - 1..].iter().all(|&f| f == at_press), "press {press}: no frame after it");
            assert_eq!((w.states.game_state, w.fade.speed), (GameState::MainMenu, 4096), "press {press}");
            assert!(!w.movie.playing && w.movie.texture.is_none() && w.movie.sound.is_none());
        }
        let mut w = world();
        w.options.controls[2] = Buttons::EAST;
        assert_eq!(frames_played(&mut w, &folder, Some(W + 30)).0, W + 109);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
