// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The game's boot before its first state (decisions F and G, the facts of the translation's core/boot.rs): the screen
//! black while the warning picture is read; then the warning fades in over 64 frames, a black tile taken away from it 4
//! less each frame; then the first state (Init) in the frame the fade-in ends. The boot's wait is its own loop: while
//! anything is queued, one update of the file queue a frame; the frame that finds it empty goes on. Files are read at
//! once (decision F: no disc waits). The original also asks for its engine's and logos' program files and the
//! 8-pixel font's picture here; the native app has its own engine and makes its fonts once from the player's disc, so
//! those requests and their waits are not made.
//!
//! The boot runs before the game's main loop: no time step, no tick, no controller read.

use engine::Services;
use engine::draw2d::{Blend, Draw, Rect, Rgb, Screen, Shape};

use crate::World;
use crate::fade::{self, kinds};

/// The boot's file by the game's number: the warning picture.
const WARNING_FILE: i32 = 1;

/// The boot's screen (the first state keeps it).
const BOOT_SCREEN: Screen = Screen { width: 320, height: 224 };

/// The fade-in: the black tile's level at the start, taken down by 4 each frame; the loop ends once it is below 0
/// (64 frames: 255 down to 3).
const FADE_START: i32 = 255;
const FADE_STEP: i32 = 4;

/// Where the boot is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BootStep {
    #[default]
    Start,
    /// The screen black while the warning picture is read.
    LoadingWarning,
    /// The warning fading in.
    FadingIn,
    /// Over: the game's states run.
    Done,
}

/// The boot's state: its step, the fade-in's tile level next drawn and the level last drawn (the warning stays as
/// last drawn until the first state draws it), the warning picture's request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Boot {
    pub step: BootStep,
    pub fade: i32,
    pub shown_level: i32,
    pub warning: Option<u32>,
}

impl Default for Boot {
    fn default() -> Boot {
        Boot { step: BootStep::Start, fade: FADE_START, shown_level: FADE_START, warning: None }
    }
}

/// The boot is over: the game's states run.
pub(crate) fn done(w: &World) -> bool {
    w.states.boot.step == BootStep::Done
}

/// One frame of the boot; true once it is over (the first state runs in this same frame).
pub(crate) fn step(w: &mut World, services: &mut Services<'_>) -> bool {
    loop {
        match w.states.boot.step {
            BootStep::Start => {
                fade::init_screen(w, services.canvas, BOOT_SCREEN);
                let name = w.data.record_name(WARNING_FILE);
                w.states.boot.warning = Some(w.files.request_picture(services.loads, &name));
                w.states.boot.step = BootStep::LoadingWarning;
            }
            BootStep::LoadingWarning => {
                if waiting(w, services) {
                    fade::clear_screen(w, services.canvas);
                    return false;
                }
                w.states.boot.step = BootStep::FadingIn;
            }
            BootStep::FadingIn => {
                let level = w.states.boot.fade;
                if level < 0 {
                    // The fade-in is over: the first state in this frame (nothing else was asked for).
                    w.states.boot.step = BootStep::Done;
                    continue;
                }
                draw_warning(w, services, level);
                w.states.boot.shown_level = level;
                w.states.boot.fade = level - FADE_STEP;
                w.files.update(services.loads, services.textures);
                return false;
            }
            BootStep::Done => return true,
        }
    }
}

/// The boot's wait, one look a frame: anything queued, one update and true (the frame passes); else false.
fn waiting(w: &mut World, services: &mut Services<'_>) -> bool {
    if w.files.length() == 0 {
        return false;
    }
    w.files.update(services.loads, services.textures);
    true
}

/// The warning picture over the screen with a black tile of `level` taken away from it (0: as it is).
fn draw_warning(w: &mut World, services: &mut Services<'_>, level: i32) {
    let tex = w.states.boot.warning.and_then(|n| w.files.picture(n));
    fade::draw_screen_picture(w, services.canvas, tex);
    let s = services.canvas.screen();
    let level = level.clamp(0, 255) as u8;
    services.canvas.add(Draw {
        layer: fade::PICTURE_LAYER - 1,
        blend: Blend::Subtract,
        dither: false,
        kind: kinds::FADE,
        shape: Shape::Fill {
            rect: Rect { x: 0, y: 0, width: s.width as i32, height: s.height as i32 },
            rgb: Rgb { r: level, g: level, b: level },
        },
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use crate::data::FileInfo;

    /// A world whose file table names the boot's files.
    fn world() -> World {
        let mut data = crate::GameData::default();
        data.files = (0..8).map(|i| FileInfo { folder: "1ST".into(), name: format!("F{i}"), kind: "BIN".into(), size: 0 }).collect();
        let mut w = World::new(Arc::new(data));
        crate::files::new_frame(&mut w);
        w
    }

    fn with_services(f: impl FnOnce(&mut Services<'_>)) {
        let mut pace = engine::pace::Pace::new();
        let mut loads = engine::loads::Loads::new(std::path::Path::new("/nonexistent"));
        let mut canvas = engine::draw2d::Canvas::new(crate::FIRST_SCREEN);
        let mut textures = engine::draw2d::Textures::new();
        let mut settings = engine::settings::Settings::open(std::path::Path::new("/nonexistent/settings.txt"));
        let mut saves = engine::save_files::Saves::none();
        let mut scene = engine::scene::Frame::default();
        let mut services = Services {
            pace: &mut pace,
            loads: &mut loads,
            canvas: &mut canvas,
            textures: &mut textures,
            scene: &mut scene,
            mixer: None,
            settings: &mut settings,
            saves: &mut saves,
        };
        f(&mut services);
    }

    /// Frames until the boot is over, with each frame's step, and whether the warning's entry finished in the first
    /// frame (its look made in the frame it was asked for).
    fn run(w: &mut World, services: &mut Services<'_>) -> (Vec<BootStep>, bool) {
        let mut steps = Vec::new();
        let mut first_in = false;
        for frame in 0..2000 {
            // A frame is 1/60 s in the app and the loads' reader has it: each load asked is in by the next frame.
            services.loads.settle();
            w.files.new_frame();
            let over = step(w, services);
            if frame == 0 {
                first_in = w.files.finished == 1;
            }
            steps.push(w.states.boot.step);
            if over {
                return (steps, first_in);
            }
        }
        panic!("the boot not over in 2000 frames");
    }

    /// Decisions F and G: black while the warning is read (one look, its entry finishing on the update that finds it
    /// in, the emptying seen a frame later), the warning's 64 frames of fade-in, then the first state in the frame the
    /// fade-in ends. The warning is the boot's only request.
    #[test]
    fn the_boots_frames() {
        let mut w = world();
        with_services(|services| {
            let (steps, first_in) = run(&mut w, services);
            let count = |s: BootStep| steps.iter().filter(|&&x| x == s).count();
            // Asked and looked at in the same frame: in at that look (read at once) black for 1 frame, else for 2
            // (the next frame's look finishes it).
            let black = if first_in { 1 } else { 2 };
            assert_eq!(count(BootStep::LoadingWarning), black);
            assert_eq!(count(BootStep::FadingIn), 64);
            assert_eq!(steps.len(), black + 64 + 1);
            assert_eq!(*steps.last().unwrap(), BootStep::Done);
        });
        assert_eq!((w.files.asked, w.files.finished), (1, 1), "the warning picture, the boot's only request");
        assert_eq!(w.states.boot.warning, Some(0), "the game's first request");
        assert_eq!(w.states.boot.shown_level, 3, "the last fade-in frame takes 3 away");
        assert!(done(&w));
    }
}
