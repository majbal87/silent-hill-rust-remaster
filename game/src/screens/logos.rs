// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Konami and KCET logos (U9a, the facts of screens/boot_logos.rs): each faded in over five seconds, shown for
//! three at most (any button cuts it short), faded out, on a white screen, while the game asks for what play needs.
//! Under the KCET logo the settings are read from the settings file and what follows is chosen once the save list is
//! read: with no save the intro movie, then the title; with a save the autoload when the options say so (or a check
//! run starts from a save), else the intro. Each logo's frame looks at the save list, as the original's.
//!
//! Each logo's state does one frame of its own loop a call (the main pass does not run for it): the controller read,
//! its step, the logo drawn, then the fade and the file queue moved on. A wait for the file queue holds the logo's loop
//! where it waits, as the translation's wait for an empty queue does: it begins in its frame, then a frame passes
//! before each look at the queue, one update a look; once a look finds it empty, a frame more; the step goes on in the
//! frame after. Inside it the controller is not read, nothing moves but the queue and the picture stays.

use engine::Services;
use engine::controller::PadFrame;
use engine::draw2d::{Blend, Draw, Rect, Rgb, Screen, Shape, TexId, Tint};
use engine::named::{Leaf, Named, Visitor};
use engine::settings::Settings;

use crate::fade::{self, at, corners, kinds, overlay, rect_at};
use crate::files;
use crate::{GameState, LoadWait, World, input, states};

/// The coordinate spaces of the 2D draws: the Konami logo's, 640 x 448; the one after the KCET logo, 320 x 224.
const KONAMI_SCREEN: Screen = Screen { width: 640, height: 448 };
const AFTER_SCREEN: Screen = Screen { width: 320, height: 224 };

/// Files: the KCET logo's picture; the item models and the blood's picture (the picture file BLD) the Konami logo asks
/// for; the effects' picture (BG_ETC: the flies, the bugs, the lamps' glow, the snow and the rain) the KCET logo asks
/// for.
/// The 3D scene draws the blood and the effects from its own pictures made from the same files (`pictures3d`), which
/// the hand-over names and the engine loads. The game's code files (its program parts, the movie player, the two the KCET logo
/// read and never ran) are never asked for: the app has no code files, and their reads end inside the logos' fades,
/// so no wait the player sees comes from them.
const KCET_LOGO_FILE: i32 = 9;
pub(crate) const ITEM_MODELS_FILE: i32 = 197;
const BLOOD_FILE: i32 = 1802;
const EFFECTS_FILE: i32 = 1799;

/// The Konami logo's steps.
const KONAMI_START: i32 = 0;
const KONAMI_FADING_IN: i32 = 1;
const KONAMI_SHOWN: i32 = 2;
const KONAMI_FADING_OUT: i32 = 3;

/// The KCET logo's steps: start, the settings and save check, the four outcomes (no settings place, none free, no
/// save, a save; the first two were the memory card's and are gone), the logo shown and its fade-out.
const KCET_START: i32 = 0;
const CHECK_SAVES: i32 = 1;
const NO_SAVE: i32 = 4;
const HAS_SAVE: i32 = 5;
const KCET_SHOWN: i32 = 6;
const KCET_FADING_OUT: i32 = 7;

/// A logo shows for three seconds at most; the logos fade in 5 s (Q12 a second).
const LOGO_FRAMES: i32 = 3 * 60;
const FADE_SPEED: i32 = 819;

/// The logos' places from the screen's centre, their size; the white tile behind them; their overlay layer.
const KONAMI_LOGO: Rect = Rect { x: -192, y: -192, width: 384, height: 384 };
const KCET_LOGO: Rect = Rect { x: -208, y: -80, width: 416, height: 160 };
const WHITE_TILE: Rect = Rect { x: -320, y: -240, width: 640, height: 480 };
const LOGO_LAYER: i32 = 15;

/// Asks the file queue for file `number`: a picture handed to the GPU once in. Its request.
pub(super) fn read_picture(w: &mut World, services: &mut Services<'_>, number: i32) -> u32 {
    let name = w.data.record_name(number);
    w.files.request_picture(services.loads, &name)
}

/// The game state's first step to `step`, the others and the step's time from 0.
fn set_game_step(w: &mut World, step: i32) {
    w.states.steps = [step, 0, 0];
    w.states.step_time = 0;
}

/// Any button held on the player's controller.
fn any_held(w: &World) -> bool {
    w.input.pads.first().is_some_and(|p| !p.held.is_empty())
}

/// The end of a logo's frame: the fade, then the file queue moved on, then the look at the save list. Inside a wait
/// (faded out or idle, so the fade only draws) the queue's update is the wait's own.
fn end_frame(w: &mut World, services: &mut Services<'_>) {
    fade::update_fade(w, services);
    if !in_wait(w) {
        w.files.update(services.loads, services.textures);
    }
    crate::saves::update_list(w, services.saves);
}

/// The logo's loop is held inside a wait for the file queue.
fn in_wait(w: &World) -> bool {
    w.clock.load_wait != LoadWait::None
}

/// The wait for the file queue to empty, a frame a call: it begins (vibration pattern 0 and its update) in this frame;
/// each later frame is one look, one update a look; once a look finds it empty, a frame more. True in the frame after
/// that, when the step goes on.
fn wait_for_files(w: &mut World, services: &mut Services<'_>) -> bool {
    match w.clock.load_wait {
        LoadWait::None => {
            files::begin_wait(w);
            w.clock.load_wait = LoadWait::Begun;
            false
        }
        LoadWait::Begun | LoadWait::Waiting => {
            let empty = files::wait_until_empty(w, services);
            w.clock.load_wait = if empty { LoadWait::Emptied } else { LoadWait::Waiting };
            false
        }
        LoadWait::Emptied => {
            w.clock.load_wait = LoadWait::None;
            true
        }
    }
}

/// The Konami logo's state, a frame a call: the screen and the fade-in set up, the KCET logo and what play needs asked
/// for; faded in, shown, faded out; then the KCET logo once the file queue is empty.
pub(super) fn konami_logo(w: &mut World, services: &mut Services<'_>, pads: &[PadFrame]) {
    if !in_wait(w) {
        input::read(w, pads);
    }
    crate::text::keep_font(w, services);
    match w.states.steps[0] {
        KONAMI_START => {
            fade::init_screen(w, services.canvas, KONAMI_SCREEN);
            fade::start_fade_in(w);
            w.fade.speed = FADE_SPEED;
            w.logos.kcet_picture = Some(read_picture(w, services, KCET_LOGO_FILE));
            // Harry's model (his library, its pictures and his base animations, kept for the session: the world's
            // set-up takes his bones from them), the items' model library (kept by the map's objects, decision
            // ITEMMODELS), the blood's picture.
            crate::chars::load_model(w, services, crate::chars::HARRY);
            crate::map::read_item_models(w, services, ITEM_MODELS_FILE);
            crate::effects::blood::ask_pictures(w, services);
            w.states.steps[0] = w.states.steps[0].wrapping_add(1);
        }
        KONAMI_FADING_IN => {
            if fade::fade_idle(w) {
                w.states.steps[0] = KONAMI_SHOWN;
            }
        }
        KONAMI_SHOWN => {
            if any_held(w) || w.states.state_time > LOGO_FRAMES {
                fade::continue_fade_out(w);
                w.fade.speed = FADE_SPEED;
                w.states.steps[0] = KONAMI_FADING_OUT;
            }
        }
        KONAMI_FADING_OUT => {
            if fade::faded_out(w) && wait_for_files(w, services) {
                states::set_game_state(w, GameState::KcetLogo);
            }
        }
        _ => {}
    }
    let logo = w.logos.konami_picture.and_then(|n| w.files.picture(n));
    draw_logo(w, services, logo, KONAMI_LOGO);
    end_frame(w, services);
}

/// The KCET logo's state, a frame a call: the settings to their defaults and the logo faded in; then the settings
/// read from the settings file and what follows chosen (no save: the intro); the logo shown and faded out; then the
/// settings applied, the title picture and the first demo's state asked for, and the next state once the file queue is
/// empty.
pub(super) fn kcet_logo(w: &mut World, services: &mut Services<'_>, pads: &[PadFrame]) {
    if !in_wait(w) {
        input::read(w, pads);
    }
    crate::text::keep_font(w, services);
    match w.states.steps[0] {
        KCET_START => {
            crate::settings::restore_defaults(w, services);
            fade::start_fade_in(w);
            w.fade.speed = FADE_SPEED;
            w.logos.effects_picture = Some(read_picture(w, services, EFFECTS_FILE));
            w.states.steps[0] = w.states.steps[0].wrapping_add(1);
        }
        CHECK_SAVES => {
            // Once the queue is empty, the save list looked at each frame until it is read (read at once: it is).
            if fade::fade_idle(w) && (w.logos.reading_saves || wait_for_files(w, services)) {
                w.logos.reading_saves = !crate::saves::update_list(w, services.saves);
                if !w.logos.reading_saves {
                    w.states.steps[0] = check_saves(w, services.settings, services.saves);
                }
            }
        }
        NO_SAVE => {
            w.logos.next_state = GameState::MovieIntro;
            set_game_step(w, KCET_SHOWN);
        }
        HAS_SAVE => {
            // The settings came from the settings file at the check (the original read them from the save's card).
            let autoload = w.options.auto_load || w.save_list.start.is_some();
            w.logos.next_state = if autoload { GameState::AutoLoadSavegame } else { GameState::MovieIntro };
            set_game_step(w, KCET_SHOWN);
        }
        KCET_SHOWN => {
            if any_held(w) || w.states.state_time > LOGO_FRAMES {
                fade::continue_fade_out(w);
                w.fade.speed = FADE_SPEED;
                w.states.steps[0] = w.states.steps[0].wrapping_add(1);
            }
        }
        KCET_FADING_OUT => {
            if fade::faded_out(w) {
                if !w.logos.leaving {
                    crate::settings::apply(w, services);
                    fade::init_screen(w, services.canvas, AFTER_SCREEN);
                    if w.logos.next_state == GameState::AutoLoadSavegame {
                        crate::saves::screen::load_picture(w, services);
                    } else {
                        super::title::load_title_image(w, services);
                    }
                    // The demo chosen (the list's first, as nothing has played) and its start asked for (Version 1
                    // the same: reference/v1/native/src/screens/boot_logos.rs:309-310).
                    input::demo::next_demo(w, 0);
                    input::demo::load_state(w, services);
                    w.logos.leaving = true;
                }
                if wait_for_files(w, services) {
                    w.logos.leaving = false;
                    let next = w.logos.next_state;
                    states::set_game_state(w, next);
                }
            }
        }
        _ => {}
    }
    let logo = w.logos.kcet_picture.and_then(|n| w.files.picture(n));
    draw_logo(w, services, logo, KCET_LOGO);
    end_frame(w, services);
}

/// The settings and save check: the game's options read from the settings file when it holds them; then a save or
/// none, by the save list (its choice the newest, or a check run's start save).
fn check_saves(w: &mut World, settings: &Settings, saves: &engine::save_files::Saves) -> i32 {
    if !settings.under(GAME_KEYS).is_empty() {
        read_options(w, settings);
    }
    if crate::saves::listed(saves) > 0 { HAS_SAVE } else { NO_SAVE }
}

/// The settings file's keys of the game's options.
const GAME_KEYS: &str = "game.";

/// The game's options read from the settings file by their field names (`game.<field>`, a list's elements
/// `game.<list>.<n>`); a key missing or not read keeps its value. Then the touch pad's line (`settings::read_touch_pad`:
/// Item when there is none).
pub(crate) fn read_options(w: &mut World, settings: &Settings) {
    let mut keys = FromKeys { settings, list: None };
    w.options.visit(&mut keys);
    crate::settings::read_touch_pad(&mut w.options, settings);
    // Always stereo (the owner, Dec 4: the Options' Sound row is out): a stored mono is not taken.
    w.options.mono = false;
}

/// The game's options as the settings file's keys and values, every one (what `read_options` reads back): the controls
/// as the 16 buttons, the touch pad in its own line.
pub(crate) fn options_keys(w: &mut World) -> Vec<(String, String)> {
    let mut keys = ToKeys { keys: Vec::new(), list: None };
    let mut options = w.options.clone();
    crate::settings::set_touch_pad(&mut options, 0);
    options.visit(&mut keys);
    keys.keys.push(crate::settings::touch_pad_key(&w.options));
    keys.keys
}

/// The key of the next value named `name`: a list's elements numbered.
fn key_of(list: &mut Option<(String, usize)>, name: &str) -> String {
    match list {
        Some((list, next)) if list == name => {
            *next += 1;
            format!("{GAME_KEYS}{name}.{}", *next - 1)
        }
        _ => format!("{GAME_KEYS}{name}"),
    }
}

struct ToKeys {
    keys: Vec<(String, String)>,
    list: Option<(String, usize)>,
}

impl Visitor for ToKeys {
    fn leaf(&mut self, name: &str, value: Leaf<'_>) {
        let text = match value {
            Leaf::I8(v) => v.to_string(),
            Leaf::I16(v) => v.to_string(),
            Leaf::I32(v) => v.to_string(),
            Leaf::I64(v) => v.to_string(),
            Leaf::U8(v) => v.to_string(),
            Leaf::U16(v) => v.to_string(),
            Leaf::U32(v) => v.to_string(),
            Leaf::U64(v) => v.to_string(),
            Leaf::F32(v) => v.to_string(),
            Leaf::Bool(v) => v.to_string(),
            Leaf::Text(v) => v.clone(),
            Leaf::Bytes(_) => return,
        };
        self.keys.push((key_of(&mut self.list, name), text));
    }
    fn enter(&mut self, _name: &str) {}
    fn leave(&mut self) {}
    fn list(&mut self, name: &str, _len: &mut usize) {
        self.list = Some((name.to_string(), 0));
    }
}

struct FromKeys<'a> {
    settings: &'a Settings,
    /// The list being read and its next element.
    list: Option<(String, usize)>,
}

impl Visitor for FromKeys<'_> {
    fn leaf(&mut self, name: &str, value: Leaf<'_>) {
        let key = key_of(&mut self.list, name);
        let Some(text) = self.settings.get(&key).map(str::trim) else {
            return;
        };
        fn set<T: std::str::FromStr>(to: &mut T, text: &str) {
            if let Ok(v) = text.parse() {
                *to = v;
            }
        }
        match value {
            Leaf::I8(v) => set(v, text),
            Leaf::I16(v) => set(v, text),
            Leaf::I32(v) => set(v, text),
            Leaf::I64(v) => set(v, text),
            Leaf::U8(v) => set(v, text),
            Leaf::U16(v) => set(v, text),
            Leaf::U32(v) => set(v, text),
            Leaf::U64(v) => set(v, text),
            Leaf::F32(v) => set(v, text),
            Leaf::Bool(v) => set(v, text),
            Leaf::Text(v) => *v = text.to_string(),
            Leaf::Bytes(_) => {}
        }
    }
    fn enter(&mut self, _name: &str) {}
    fn leave(&mut self) {}
    fn list(&mut self, name: &str, _len: &mut usize) {
        self.list = Some((name.to_string(), 0));
    }
}

/// A logo and the white tile behind it, at the back of the overlay: the tile drawn first.
fn draw_logo(_w: &World, services: &mut Services<'_>, logo: Option<TexId>, place: Rect) {
    let canvas = &mut *services.canvas;
    add_white_tile(canvas);
    if let Some(tex) = logo {
        let p = at(canvas, place.x, place.y);
        canvas.add(Draw {
            layer: overlay(LOGO_LAYER),
            blend: Blend::Opaque,
            dither: false,
            kind: kinds::LOGO,
            shape: Shape::Picture {
                tex,
                src: Rect { x: 0, y: 0, width: place.width, height: place.height },
                dst: corners(p.x, p.y, place.width, place.height),
                tint: Tint::NONE,
            },
        });
    }
}

/// The white tile over the whole screen that the fade darkens.
fn add_white_tile(canvas: &mut engine::draw2d::Canvas) {
    canvas.add(Draw {
        layer: overlay(LOGO_LAYER),
        blend: Blend::Opaque,
        dither: false,
        kind: kinds::WHITE_TILE,
        shape: Shape::Fill { rect: rect_at(canvas, WHITE_TILE), rgb: Rgb { r: 255, g: 255, b: 255 } },
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{FileInfo, GameData};
    use crate::files::After;
    use crate::records::models::{Model, Models};
    use engine::controller::Buttons;

    /// A stored mono setting is ignored (the owner, Dec 4: the Options' Sound row is out, the game always plays
    /// stereo); the other options read as before.
    #[test]
    fn a_stored_mono_is_ignored() {
        let dir = std::env::temp_dir().join(format!("sh-mono-ignored-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("settings.txt");
        std::fs::write(&path, "game.mono=true\ngame.music_volume=40\n").unwrap();
        let mut w = World::new(std::sync::Arc::new(GameData::default()));
        read_options(&mut w, &Settings::open(&path));
        assert_eq!((w.options.mono, w.options.music_volume), (false, 40));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn services_and<R>(settings_text: &str, f: impl FnOnce(&std::path::Path, &mut Services<'_>) -> R) -> R {
        let dir = std::env::temp_dir().join(format!("sh-logos-{}-{}", std::process::id(), settings_text.len()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("settings.txt");
        std::fs::write(&path, settings_text).unwrap();
        let mut pace = engine::pace::Pace::new();
        let mut loads = engine::loads::Loads::new(&dir);
        let mut canvas = engine::draw2d::Canvas::new(crate::FIRST_SCREEN);
        let mut textures = engine::draw2d::Textures::new();
        let mut settings = Settings::open(&path);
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
        let r = f(&dir, &mut services);
        let _ = std::fs::remove_dir_all(&dir);
        r
    }

    /// Steps a logo state a frame at a time, as the app does, until it leaves or `most` frames pass; the frames it
    /// took. In the app a frame is 1/60 s of real time and the loads run on their own thread meanwhile, so a load asked
    /// in one frame is in by the next (a missing record finishes at once); here the frames run back to back, so before
    /// each frame the loads are given the time until they are in. `until` ends the run early at the frame it holds.
    fn run(
        w: &mut World,
        services: &mut Services<'_>,
        state: GameState,
        most: i32,
        until: impl Fn(&World) -> bool,
    ) -> i32 {
        for frame in 1..=most {
            loads_in(services);
            w.states.state_time += 1;
            w.files.new_frame();
            match state {
                GameState::KonamiLogo => konami_logo(w, services, &[]),
                _ => kcet_logo(w, services, &[]),
            }
            if w.states.game_state != state || until(w) {
                return frame;
            }
        }
        most
    }

    /// A frame's start for the loads: every load asked is in (the app's frame start, `Loads::settle`).
    fn loads_in(services: &mut Services<'_>) {
        services.loads.settle();
    }

    /// Both logos with no button: each fades in (819 Q12 a second, 13 a frame at 68: 315 frames from 4095), shows
    /// to three seconds, fades out (315 frames, then a frame to out); each wait for the file queue takes its frame, a
    /// look a frame and a frame more; the KCET logo reads the settings file's options and leads to the intro, the title
    /// picture and the first demo's state asked for.
    #[test]
    fn both_logos_to_the_intro() {
        services_and("game.music_volume=77\ngame.controls.2=8\ngame.screen_x=3\n", |_, services| {
            // The game's demo list: its first demo's start is the one asked for.
            let mut data = crate::GameData::default();
            data.demos = vec![[1602, 1618], [1603, 1619]];
            let mut w = World::new(std::sync::Arc::new(data));
            w.clock.delta_time_raw = 68;
            w.states.game_state = GameState::KonamiLogo;
            run(&mut w, services, GameState::KonamiLogo, 1, |_| false);
            assert_eq!(services.canvas.screen(), KONAMI_SCREEN);
            let frames = run(&mut w, services, GameState::KonamiLogo, 2000, |_| false);
            // Faded in at frame 315, the fade idle at 316, shown at 317; past three seconds at 318, fading out from
            // there to full at 632 (315 updates), out at 633; seen out at 634, where the wait begins; at 635 its look
            // finds the queue empty, a frame more: the KCET logo at 636.
            assert_eq!(frames, 636);
            assert_eq!(w.states.game_state, GameState::KcetLogo);
            run(&mut w, services, GameState::KcetLogo, 1, |_| false);
            // Faded in at 315, idle at 316; seen idle at 317, where the wait begins; at 318 its look finds the queue
            // empty, a frame more: the settings read at 319, no save at 320, shown at 321 and past three seconds,
            // full at 635, out at 636; at 637 the settings applied, the title picture asked for and then the first
            // demo's state (the last request), and the wait begins.
            let frames = run(&mut w, services, GameState::KcetLogo, 2000, |w| w.logos.leaving);
            assert_eq!(frames, 637);
            assert_eq!(w.title.picture.map(|n| n + 2), Some(w.files.asked));
            assert_eq!(services.canvas.screen(), AFTER_SCREEN);
            // The title picture and the demo's state asked this frame are looked at from the next, in by then: the
            // look at 638 finishes the picture, the one at 639 the demo's state, the one at 640 finds the queue empty,
            // a frame more: the intro at 641.
            assert_eq!(w.states.game_state, GameState::KcetLogo);
            assert_eq!(run(&mut w, services, GameState::KcetLogo, 4, |_| false), 4);
            assert_eq!(w.states.game_state, GameState::MovieIntro);
            assert_eq!((w.options.music_volume, w.options.controls[2], w.options.screen_x), (77, Buttons::START, 3));
        });
    }

    /// A button held cuts the shown logo short.
    #[test]
    fn a_button_cuts_the_logo_short() {
        services_and("", |_, services| {
            let mut w = World::default();
            w.clock.delta_time_raw = 68;
            w.states.game_state = GameState::KonamiLogo;
            w.states.steps[0] = KONAMI_SHOWN;
            let pad = PadFrame { buttons: Buttons::SOUTH, ..PadFrame::default() };
            konami_logo(&mut w, services, &[pad]);
            assert_eq!((w.states.steps[0], w.fade.status), (KONAMI_FADING_OUT, 3));
        });
    }

    /// KONAMI_START asks the file queue in the game's order: the KCET logo, Harry's model (his character's library
    /// models/CHARA-HARRY and base animations anims/HB_BASE, kept as his kind's model for the world's set-up), the
    /// items' model library (file 197's record models/BG-BG_ITEM, its entry kept in the map's objects), the blood's
    /// pictures (where the game reads the blood's picture file).
    #[test]
    fn konami_start_asks_the_item_models() {
        services_and("items", |dir, services| {
            let mut items = Models { models: vec![Model { name: "AIDKIT_N".into(), ..Model::default() }], ..Models::default() };
            engine::named::write_record(dir, "BG-BG_ITEM", &mut items).unwrap();
            let mut data = GameData::default();
            data.files.resize(2044, FileInfo::default());
            data.files[197] = FileInfo { folder: "BG".into(), name: "BG_ITEM".into(), kind: "PLM".into(), size: 0 };
            data.files[58] = FileInfo { folder: "ANIM".into(), name: "HB_BASE".into(), kind: "ANM".into(), size: 0 };
            data.files[1422] = FileInfo { folder: "CHARA".into(), name: "HARRY".into(), kind: "PLM".into(), size: 0 };
            data.tables3d.characters.resize(2, Default::default());
            data.tables3d.characters[crate::chars::HARRY as usize].animation_file = 58;
            data.tables3d.characters[crate::chars::HARRY as usize].model_file = 1422;
            let mut w = World::new(std::sync::Arc::new(data));
            w.states.game_state = GameState::KonamiLogo;
            konami_logo(&mut w, services, &[]);
            assert_eq!(w.files.asked, 11);
            let entries: Vec<_> = w.files.entries.iter().map(|e| (e.number, e.after)).collect();
            let after = [After::Picture, After::Nothing, After::Nothing, After::Nothing];
            assert_eq!(entries[..4], (0..4).zip(after).collect::<Vec<_>>()[..]);
            assert!(entries[4..].iter().all(|&(_, a)| a == After::Nothing), "the blood's seven pictures");
            assert!(w.chars.models.kind(crate::chars::HARRY).is_some(), "Harry's model kept for the world's set-up");
            let item_load = w.files.entries[3].load;
            let kept = format!("{:?}", w.map.objects.items);
            assert!(kept.contains(&format!("Asked {{ number: 3, load: {item_load:?} }}")), "{kept}");
            loads_in(services);
            let taken = services.loads.take::<Models>(item_load).expect("models/BG-BG_ITEM asked");
            assert_eq!(taken.models[0].name, "AIDKIT_N");
        });
    }

    /// A picture record as the converter writes it, under the file queue's `files` kind (the effects' picture's
    /// file read by number).
    #[derive(Default)]
    struct FilePicture {
        width: u32,
        height: u32,
        texels: Vec<u8>,
    }

    impl engine::named::Named for FilePicture {
        fn visit(&mut self, v: &mut dyn engine::named::Visitor) {
            use engine::named::Field;
            self.width.visit_field("width", v);
            self.height.visit_field("height", v);
            self.texels.visit_field("texels", v);
        }
    }

    impl engine::named::Record for FilePicture {
        const KIND: &'static str = "files";
    }

    /// KCET_START reads the effects' picture, its one file-queue request (a picture; no code file is asked for). The
    /// frame's own end runs the queue's update, which finishes request 0 when its load is already in (the loads run on
    /// their own thread): the entries still queued are those from the finished count on, and once every load is in,
    /// request 0 has made a picture.
    #[test]
    fn kcet_start_reads_the_effects_picture() {
        services_and("particles", |dir, services| {
            let mut effects = FilePicture { width: 1, height: 1, texels: vec![255; 4] };
            engine::named::write_record(dir, &format!("file-{EFFECTS_FILE}"), &mut effects).unwrap();
            let mut w = World::default();
            w.states.game_state = GameState::KcetLogo;
            kcet_logo(&mut w, services, &[]);
            assert_eq!(w.states.steps[0], CHECK_SAVES);
            assert_eq!(w.files.asked, 1);
            assert!(w.files.finished <= 1, "the frame's update finishes at most one request");
            let asked = [(0, After::Picture)];
            let entries: Vec<_> = w.files.entries.iter().map(|e| (e.number, e.after)).collect();
            assert_eq!(entries, asked[w.files.finished as usize..]);
            loads_in(services);
            assert!(w.files.finish_in(services.loads, services.textures));
            let pictures: Vec<_> = w.files.pictures.iter().map(|&(n, _)| n).collect();
            assert_eq!(pictures, [0]);
        });
    }
}
