// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The engine's core: the plain-data faces the game calls and hands over. No window, graphics card, sound device or
//! thread of the game's own lives here, so the game's rules build and test without a screen. The engine knows nothing
//! of Silent Hill: the game depends on the engine, never the other way (RULES 7).

pub mod assets;
pub mod black_level;
pub mod controller;
pub mod controller_sound;
pub mod draw2d;
pub mod hdr;
pub mod loads;
pub mod looks;
pub mod mixer;
pub mod named;
pub mod pace;
pub mod picture;
pub mod save_files;
pub mod scene;
pub mod settings;
pub mod window;

/// What the game's step is handed: the engine's services, each borrowed for the step. The game asks for records
/// (`loads`), adds its 2D draws (`canvas`, `textures`), hands over what exists this step (`scene`), plays sound
/// through the mixer when there is one (none in the headless runner and the tests), and reads and writes its settings
/// and saves.
pub struct Services<'a> {
    pub pace: &'a mut pace::Pace,
    pub loads: &'a mut loads::Loads,
    pub canvas: &'a mut draw2d::Canvas,
    pub textures: &'a mut draw2d::Textures,
    pub scene: &'a mut scene::Frame,
    pub mixer: Option<&'a mixer::Mixer>,
    pub settings: &'a mut settings::Settings,
    pub saves: &'a mut save_files::Saves,
}
