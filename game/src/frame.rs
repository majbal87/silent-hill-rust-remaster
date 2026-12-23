// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! The game's frame (U0): one call is one frame, called by the app after its wait and its controller read; it never
//! waits. The states' times count every frame. The logos run one frame of their own loop per call, the whole loop one
//! tick of the main loop: its first frame takes the tick's top. A logo changes the state inside a frame it shows, so
//! the frame after is the tick's rest. A movie runs as its own loop (screens/movie.rs): the state's function that
//! begins it is held there, inside its tick, and each frame after runs only the movie's player (no fade, no sound
//! tasks, no load queue, no tick); on the frame the movie ends the state's function goes on from its call and the
//! tick's rest runs once, the step after counting every frame the movie took. The main pass, in its order: the tick's top (once its step's
//! frames are counted: a tick that ended in gameplay counts them on to the least frames a step, and until then nothing
//! else runs and the app presents the same picture again; then the step's time, ticks + 1, the controller frame into
//! the game's buttons, the warm reset check), the tick's hand-over begun and the music's flags cleared, the state's
//! function, the attract demo's step (`input::demo`), the warm reset check, the fade, the sound tasks, the load queue
//! when the sound is idle, vibration, the
//! tick's world handed over, then the tick's end (clock.rs: the next step's frames counted by the play
//! state the tick ends in). A tick that ends in gameplay with no fade running and its frames already enough has no
//! frame to wait for: the next tick runs in the same frame, and its picture is the one shown. A state that waits
//! inside its frame (the Options' 8-frame entry wait) holds the pass for those frames, then the same frame goes on with
//! the state's function again (the fade not moved meanwhile), and the step after counts every frame passed. While a
//! warm boot runs, it alone steps, a step a frame. The song player's ticks fall in every frame.

mod init;

use engine::Services;
use engine::controller::PadFrame;

use crate::{GameState, LoadWait, Step, World, files, input, map, play, screens, sound, states};

pub(crate) fn step(w: &mut World, services: &mut Services<'_>, pads: &[PadFrame]) -> Step {
    // The answer to the step before's question to its picture, as the frame starts (never waiting for the card).
    crate::effects::flare::take_answer(w);
    let frames = services.pace.frames_since_last();
    let step = step_frames(w, services, pads, frames);
    services.canvas.text = Some(crate::fade::kinds::TEXT);
    services.canvas.grey = Some(map::GREY);
    services.canvas.full_colour = Some(screens::CONTROLLER_PICTURE);
    (services.canvas.shows, services.canvas.screen_name) = shows(w, services.canvas);
    step
}

/// What the frame's picture shows, as HDR lifts it (engine::draw2d `Shows`), and which 2D screen it is (HDR's values
/// of one screen): Version 1's rule (its addons screen_2d.rs `rule` and `identity`) on the game's own state.
/// - a movie while one plays (its name);
/// - the item screen, its 3D items too (`items`, or `results` after an ending);
/// - a menu: the title (`title`), the load and save screens (`load`, `save`), the Options and its screens (`options`,
///   `options-screen-position`, `options-controller`, `options-extra`); the Brightness screen's and the Graphics &
///   Music page's own rows are the app's, over which HDR shows today's picture (`Shows::Covered`);
/// - the paper map, on its screen or drawn by an event (its picture's name; an event: while one runs);
/// - in play, a close-up where an event's still picture, or a picture from the disc drawn whole, lies over the game
///   (the topmost whole one's name);
/// - a logo or tip: the boot's screens (`warning`, `konami`, `kcet`, `memory-card`, `auto-load`), the game over
///   (`game-over`, a tip by its picture's name), the credits (`credits`);
/// - else play (Version 1's none: the load screens, a movie's state before and after it): the text lifted by itself.
fn shows(w: &World, canvas: &engine::draw2d::Canvas) -> (engine::draw2d::Shows, Option<String>) {
    use engine::draw2d::{Shape, Shows};
    let named = |s: &str| Some(s.to_string());
    // The pictures from the disc drawn whole (at least 256 x 224 of their texels: Version 1's whole cover), of kind
    // `kind` or any but the paper map's, and the topmost one's name (of the kind's draws else).
    let whole = |d: &engine::draw2d::Draw| match d.shape {
        Shape::Picture { tex, src, .. } if src.width >= 256 && src.height >= 224 => w.files.picture_name(tex),
        _ => None,
    };
    let picture = |kind: Option<engine::draw2d::DrawKind>| {
        let of = |d: &&engine::draw2d::Draw| kind.map_or(d.kind != screens::paper_map::PAPER_MAP, |k| d.kind == k);
        let top = canvas.draws().iter().filter(of).filter(|d| whole(d).is_some()).max_by_key(|d| d.layer);
        let top = top.or_else(|| canvas.draws().iter().filter(of).max_by_key(|d| d.layer))?;
        let Shape::Picture { tex, .. } = top.shape else { return None };
        w.files.picture_name(tex).map(str::to_string)
    };
    // Both only while an event runs (Version 1's sysState 10).
    let event = w.states.play_state == crate::PlayState::EventCall;
    let close_up = event && canvas.draws().iter().any(|d| {
        d.kind == crate::events::screen::STILL_PICTURE || d.kind != screens::paper_map::PAPER_MAP && whole(d).is_some()
    });
    if screens::movie_on(w) {
        let name = w.movie.name.rsplit('/').next().unwrap_or(w.movie.name);
        return (Shows::Movie, (!name.is_empty()).then(|| name.to_string()));
    }
    let options = |step: i32| match step {
        2 => named("options-screen-position"),
        4 => named("options-controller"),
        14 | 15 => named("options-extra"),
        _ => named("options"),
    };
    match w.states.game_state {
        GameState::Init => (Shows::Logo, named("warning")),
        GameState::KonamiLogo => (Shows::Logo, named("konami")),
        GameState::KcetLogo => (Shows::Logo, named("kcet")),
        GameState::MovieIntroFadeIn => (Shows::Logo, named("memory-card")),
        GameState::AutoLoadSavegame => (Shows::Logo, named("auto-load")),
        GameState::Credits => (Shows::Logo, named("credits")),
        GameState::MainMenu => (Shows::Menu, named("title")),
        GameState::LoadSavegameScreen => (Shows::Menu, named("load")),
        GameState::SaveScreen => (Shows::Menu, named("save")),
        // Show the game on a settings page: play's picture (screens/show_game.rs).
        GameState::Options if screens::game_shown(w) => (Shows::Play, None),
        GameState::Options if matches!(w.states.steps[0], 3 | 16..=19) => (Shows::Covered, None),
        GameState::Options => (Shows::Menu, options(w.states.steps[0])),
        GameState::InventoryScreen if (21..=25).contains(&w.states.steps[1]) => (Shows::Item, named("results")),
        GameState::InventoryScreen => (Shows::Item, named("items")),
        GameState::PaperMapScreen => (Shows::Map, picture(Some(screens::paper_map::PAPER_MAP))),
        _ if w.states.play_state == crate::PlayState::GameOver => {
            // A tip by its picture, drawn whole; the game over before it.
            let tip = canvas.draws().iter().filter(|d| whole(d).is_some()).max_by_key(|d| d.layer).and_then(whole);
            (Shows::Logo, tip.map(str::to_string).or_else(|| named("game-over")))
        }
        _ if event && canvas.draws().iter().any(|d| d.kind == screens::paper_map::PAPER_MAP) => {
            (Shows::Map, picture(Some(screens::paper_map::PAPER_MAP)))
        }
        _ if close_up => (Shows::CloseUp, picture(None)),
        _ => (Shows::Play, None),
    }
}

/// The frame, `frames` frames run after the last one (the app's pace: the frames it ran, never the clock).
fn step_frames(w: &mut World, services: &mut Services<'_>, pads: &[PadFrame], frames: u32) -> Step {
    step_frame(w, services, pads, frames)
}

fn step_frame(w: &mut World, services: &mut Services<'_>, pads: &[PadFrame], frames: u32) -> Step {
    crate::clock::frame_passed(w, frames);
    files::new_frame(w);
    // The game's boot before its first state: no tick of the main loop; the frame it ends in runs the first state.
    if w.states.game_state == GameState::Init && !screens::boot_done(w) && !screens::boot(w, services) {
        sound::run_ticks(w, services);
        return Step::Drew;
    }
    count_times(w);
    if states::warm_booting(w) {
        warm_boot(w, services, pads);
        sound::run_ticks(w, services);
        return Step::Drew;
    }
    let mut step = tick(w, services, pads);
    // The tick that ended had no frame to wait for (the main loop's end of a tick): the next tick runs in this frame,
    // its picture the one shown, with what jumped in the tick before it (the picture blends from the last one shown).
    while std::mem::take(&mut w.clock.next_now) {
        services.canvas.begin();
        let cuts = services.scene.cuts();
        if tick(w, services, pads) == Step::Drew {
            step = Step::Drew;
        }
        services.scene.keep_cuts(&cuts);
    }
    sound::run_ticks(w, services);
    step
}

/// The frame's part of a tick: the rest of a logo's tick, a frame of a state with its own loop, or the main pass.
fn tick(w: &mut World, services: &mut Services<'_>, pads: &[PadFrame]) -> Step {
    if std::mem::take(&mut w.clock.own_loop_ended) {
        // The rest of the tick of a logo's loop, a frame of its own (the logo's last frame was shown).
        return if tick_rest(w, services, pads) { Step::Drew } else { Step::Same };
    }
    if screens::movie_on(w) {
        return movie_loop(w, services, pads);
    }
    match w.states.game_state {
        state @ (GameState::KonamiLogo | GameState::KcetLogo) => own_loop(w, services, pads, state),
        _ => main_pass(w, services, pads),
    }
}

/// A frame of a playing movie's own loop: only its player; on the frame it ends, the main pass resumes the held tick
/// (the state's function goes on from its call to the movie, then the tick's rest).
fn movie_loop(w: &mut World, services: &mut Services<'_>, pads: &[PadFrame]) -> Step {
    if screens::movie_frame(w, services, pads) {
        return main_pass(w, services, pads);
    }
    Step::Drew
}

/// A frame of a state that runs its own loop (the logos): the whole loop is one tick of the main loop. Its
/// first frame is the tick's top (the time step, the tick counted, the controller read, the warm reset check); once
/// the state has changed, the next frame is the tick's rest (the warm reset check, then `finish_pass` and the tick's
/// end).
fn own_loop(w: &mut World, services: &mut Services<'_>, pads: &[PadFrame], state: GameState) -> Step {
    if !w.clock.in_own_loop {
        if let Some(step) = tick_top(w, services, pads) {
            return step;
        }
        w.clock.in_own_loop = true;
    }
    if state == GameState::KonamiLogo {
        screens::konami_logo(w, services, pads);
    } else {
        screens::kcet_logo(w, services, pads);
    }
    if w.states.game_state != state {
        // A logo changes the state inside a frame it then shows: the tick's rest is the next frame.
        w.clock.in_own_loop = false;
        w.clock.own_loop_ended = true;
    }
    Step::Drew
}

/// The rest of the tick of a state that ran its own loop: the warm reset check after the state's function, then the
/// pass's rest and the tick's end. True when the warm boot began.
fn tick_rest(w: &mut World, services: &mut Services<'_>, pads: &[PadFrame]) -> bool {
    after_state(w, services);
    if states::warm_reset_step(w) {
        warm_boot(w, services, pads);
        true
    } else {
        finish_pass(w, services);
        end_tick(w);
        false
    }
}

/// The states' times and the reset hold: one more each frame.
fn count_times(w: &mut World) {
    let s = &mut w.states;
    s.reset_hold = s.reset_hold.wrapping_add(1);
    s.state_time = s.state_time.wrapping_add(1);
    s.step_time = s.step_time.wrapping_add(1);
    s.play_state_time = s.play_state_time.wrapping_add(1);
    w.demo.idle_frames = w.demo.idle_frames.wrapping_add(1);
}

/// The controller frame into the game's buttons; while a demo plays, the demo's recorded frame in place of the
/// player's first controller (a button on the player's ends the demo, and is read as the player's).
fn read_controller(w: &mut World, pads: &[PadFrame]) {
    match input::demo::read_controller(w, pads) {
        Some(recorded) => input::read(w, &recorded),
        None => input::read(w, pads),
    }
}

/// After the state's function (main_loop.rs:121-122): the demo's step, its next recorded frame chosen, and the random
/// seed from it. Without a demo, nothing of the game's changes.
fn after_state(w: &mut World, services: &mut Services<'_>) {
    input::demo::update(w, services);
    input::demo::take_frame_seed(w);
}

/// The warm boot's step for this frame; as it ends, the controller read again (its buttons from this frame's).
fn warm_boot(w: &mut World, services: &mut Services<'_>, pads: &[PadFrame]) {
    states::warm_boot(w, services);
    if !states::warm_booting(w) {
        input::read(w, pads);
    }
}

/// A tick's top, once its step's frames are counted (a tick that ended in gameplay counts them on, a frame at a time,
/// to the least a step: until then nothing else runs and the app presents the same picture again): the step's time,
/// ticks + 1, the controller frame into the game's buttons, the warm reset check. `Some` when the frame goes no
/// further (the tick waiting; the warm boot begun).
fn tick_top(w: &mut World, services: &mut Services<'_>, pads: &[PadFrame]) -> Option<Step> {
    if crate::clock::counting(w) && !crate::clock::count_on(w) {
        return Some(Step::Same);
    }
    crate::clock::top(w);
    // The comparison build: the tick's row, its step at its top.
    #[cfg(feature = "compare")]
    crate::clock::record_step(w);
    w.clock.ticks = w.clock.ticks.wrapping_add(1);
    read_controller(w, pads);
    if states::warm_reset_step(w) {
        warm_boot(w, services, pads);
        return Some(Step::Drew);
    }
    None
}

/// The main loop's end of a tick (main_loop.rs:150-170): the next step's frames counted by the play state the tick
/// ends in (a tick that held a movie counts every frame it took); when there is no frame to wait for, the next tick
/// runs in this frame.
fn end_tick(w: &mut World) {
    w.clock.next_now = crate::clock::end_tick(w);
}

fn main_pass(w: &mut World, services: &mut Services<'_>, pads: &[PadFrame]) -> Step {
    // The game waiting inside a frame: nothing runs (the step after counts these frames).
    if w.clock.wait_frames > 0 {
        w.clock.wait_frames -= 1;
        return Step::Same;
    }
    if !std::mem::take(&mut w.clock.finish_held) {
        if let Some(step) = tick_top(w, services, pads) {
            return step;
        }
        // The tick's hand-over begun afresh and the music's flags cleared before the state's function, never on a
        // frame that resumes a held tick (main_loop.rs:106-108): a held tick keeps what it handed over before its wait.
        services.scene.clear();
        w.sound.requests.music_flags = 0;
    }
    run_state(w, services);
    // The state began a movie: the tick is held while the movie's own loop runs, its rest once the movie has ended.
    if screens::movie_on(w) {
        w.clock.finish_held = true;
        return Step::Drew;
    }
    // The state asked to wait: this frame is the wait's first; the rest of it runs once the wait is over.
    if w.clock.wait_frames > 0 {
        w.clock.wait_frames -= 1;
        w.clock.finish_held = true;
        return Step::Same;
    }
    after_state(w, services);
    if states::warm_reset_step(w) {
        warm_boot(w, services, pads);
        return Step::Drew;
    }
    finish_pass(w, services);
    // What exists this step handed over, once the pass ends drawn (main_loop.rs:180-181).
    hand_over(w, services);
    // Show the game: play's step kept, or the kept one handed over again on a settings page showing it.
    screens::show_game_after_pass(w, services);
    end_tick(w);
    Step::Drew
}

/// What exists this step, handed over from the World after the step's rules ran, the things in the order Version 1
/// links them for drawing (its in-game step, reference/v1/native/src/core/game_states.rs:136-172): the view (camera,
/// light, fog), the effects linked before Harry (the lighter's flame, the snow and rain, the map's own), the characters
/// (Harry with what he holds, then the others), the other effects, the world (the objects, then the rooms with their
/// glows), the effects among its screen effects (the light on the water), the lens flare linked after the frame; then the
/// items shown in 3D (the item view). Where faces of two things lie in one plane, the one handed over
/// first is seen (`engine::scene::Frame::handed`). It only reads the World.
fn hand_over(w: &World, services: &mut Services<'_>) {
    services.scene.clock = engine::scene::Clock { step: u64::from(w.clock.ticks) };
    services.scene.today_texels = crate::effects::TODAY_TEXELS;
    services.scene.dots_kept_today = crate::map::DOTS_KEPT_TODAY;
    services.scene.lights_kept_today = crate::map::LIGHTS_KEPT_TODAY;
    crate::map::hand_over_view(w, services);
    crate::effects::hand_over_before_characters(w, services);
    crate::chars::hand_over(w, services);
    crate::effects::hand_over(w, services);
    crate::map::hand_over_world(w, services);
    crate::effects::hand_over_after_world(w, services);
    crate::items::view::hand_over(w, services);
}

/// The rest of the main pass after the state's function: the fade, the sound tasks, the load queue when the sound is
/// idle, vibration, the lens flare's step (the saves service read its folder at once: no card's work moves on here).
/// It never runs while a movie has the screen (its own loop), so nothing is drawn over the movie.
fn finish_pass(w: &mut World, services: &mut Services<'_>) {
    crate::update_fade(w, services);
    sound::run_tasks(w, services);
    if sound::idle(w) {
        files::update(w, services);
    }
    input::update_vibration(w);
    crate::effects::flare::update(w);
}

/// The game state's function for the main pass: one arm a game state, each its own module's function. A state the
/// retail game never reaches is named here and leads back to the title, logged (`not_yet`).
fn run_state(w: &mut World, services: &mut Services<'_>) {
    let state = w.states.game_state;
    match state {
        GameState::Init => init::run(w, services),
        // The logos run as their own loop (`own_loop`), never in the main pass.
        GameState::KonamiLogo | GameState::KcetLogo => not_yet(w, state),
        GameState::MovieIntroFadeIn => not_yet(w, state),
        GameState::AutoLoadSavegame => screens::saves::autoload(w, services),
        GameState::MovieIntroAlternate => not_yet(w, state),
        GameState::MovieIntro => screens::play_intro(w, services),
        GameState::MainMenu => screens::title(w, services),
        GameState::LoadSavegameScreen => screens::saves::update(w, services),
        GameState::MovieOpening => screens::movie_opening(w, services),
        GameState::LoadScreen => map::enter_step(w, services),
        GameState::InGame => play::in_game(w, services),
        GameState::MapEvent => not_yet(w, state),
        GameState::ExitMovie => states::exit_movie(w),
        // The inventory (P7: screens/inventory/).
        GameState::InventoryScreen => screens::inventory::update(w, services),
        // The paper map (P8: screens/paper_map.rs).
        GameState::PaperMapScreen => screens::paper_map::update(w, services),
        GameState::SaveScreen => screens::saves::update(w, services),
        GameState::DebugMoviePlayer => not_yet(w, state),
        GameState::Options => screens::options(w, services),
        // The status screen's load (play/menus.rs).
        GameState::LoadStatusScreen => play::load_status_screen(w, services),
        GameState::LoadMapScreen => not_yet(w, state),
        GameState::Credits => screens::credits::update(w, services),
    }
}

/// A game state the retail game never reaches: back to the title, logged.
fn not_yet(w: &mut World, state: GameState) {
    eprintln!("[game] the game state {state:?}, which the retail game never reaches: back to the title");
    states::set_game_state(w, GameState::MainMenu);
}

/// The state waits inside its tick: this frame passes with the tick held, and the next frame runs the state's function
/// again with no time step (the main pass's wait).
fn hold_tick(w: &mut World) {
    w.clock.wait_frames = 1;
}

/// The game's wait for the file queue to empty, inside the state's tick (its frames held: no time step, the tick's
/// rest once it is over, so the step after counts them): it begins in this frame (vibration pattern 0 and its update),
/// then a frame passes before each look at the queue, one update a look; once a look finds it empty, one frame more.
/// True on the frame after that, when the state goes on.
pub(crate) fn wait_for_loads(w: &mut World, services: &mut Services<'_>) -> bool {
    match w.clock.load_wait {
        LoadWait::None => {
            files::begin_wait(w);
            w.clock.load_wait = LoadWait::Begun;
            hold_tick(w);
            false
        }
        LoadWait::Begun | LoadWait::Waiting => {
            w.clock.load_wait = if files::wait_until_empty(w, services) { LoadWait::Emptied } else { LoadWait::Waiting };
            hold_tick(w);
            false
        }
        LoadWait::Emptied => {
            w.clock.load_wait = LoadWait::None;
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{FileInfo, PICTURE};
    use std::sync::Arc;
    use std::time::Instant;

    /// What the picture shows and which 2D screen it is, as Version 1's rule names them (HDR's values of one screen).
    #[test]
    fn the_2d_screens_named() {
        use engine::draw2d::{Blend, Canvas, Draw, Point, Rect, Screen, Shape, Shows, TexId, Tint};
        let mut w = World::default();
        let mut canvas = Canvas::new(Screen { width: 320, height: 224 });
        let at = |w: &World, c: &Canvas| shows(w, c);
        let named = |s: Shows, n: &str| (s, Some(n.to_string()));
        w.states.game_state = GameState::MainMenu;
        assert_eq!(at(&w, &canvas), named(Shows::Menu, "title"));
        w.states.game_state = GameState::Options;
        for (step, want) in [(1, named(Shows::Menu, "options")), (2, named(Shows::Menu, "options-screen-position")), (14, named(Shows::Menu, "options-extra"))] {
            w.states.steps[0] = step;
            assert_eq!(at(&w, &canvas), want);
        }
        for step in [3, 16, 17, 18, 19] {
            w.states.steps[0] = step;
            assert_eq!(at(&w, &canvas), (Shows::Covered, None), "the app's own rows (the page's way in, its wait for the window's programs and its way out too): today's picture");
        }
        w.states.game_state = GameState::LoadStatusScreen;
        assert_eq!(at(&w, &canvas).0, Shows::Play, "no 2D screen of Version 1's");
        w.states.game_state = GameState::AutoLoadSavegame;
        assert_eq!(at(&w, &canvas), named(Shows::Logo, "auto-load"));
        w.states.game_state = GameState::InventoryScreen;
        w.states.steps[1] = 22;
        assert_eq!(at(&w, &canvas), named(Shows::Item, "results"));
        // In play: an event's still picture, named by its file; none while no event runs.
        w.states.game_state = GameState::InGame;
        w.files.picture_names.push((TexId(9), "pictures/STILL-CLOCK".into()));
        let dst = [Point { x: 0, y: 0 }; 4];
        let shape = Shape::Picture { tex: TexId(9), src: Rect { x: 0, y: 0, width: 320, height: 240 }, dst, tint: Tint::NONE };
        canvas.add(Draw { layer: 20, blend: Blend::Opaque, dither: true, kind: crate::events::screen::STILL_PICTURE, shape });
        assert_eq!(at(&w, &canvas).0, Shows::Play);
        w.states.play_state = crate::PlayState::EventCall;
        assert_eq!(at(&w, &canvas), named(Shows::CloseUp, "CLOCK"));
    }

    #[test]
    fn times_count_each_frame() {
        let mut w = World::default();
        w.states.state_time = 5;
        count_times(&mut w);
        count_times(&mut w);
        assert_eq!((w.states.state_time, w.states.step_time, w.states.play_state_time), (7, 2, 2));
        assert_eq!(w.states.reset_hold, 2, "the reset hold counts every frame");
    }

    /// The tick's top waits while a tick that ended in gameplay counts its frames on to the least a step: below it
    /// the frame returns at once with nothing run (the same picture), and the frame that reaches it runs the tick;
    /// 100,000 such waits take well under a frame each.
    #[test]
    fn the_tick_waits_for_the_least_frames() {
        let mut w = World::default();
        w.states.game_state = GameState::MapEvent;
        w.clock.min_frames = 2;
        w.clock.counting = Some(0);
        w.clock.counted_at = 0;
        let started = Instant::now();
        for _ in 0..100_000 {
            let mut v = World::default();
            v.clock = w.clock.clone();
            v.states = w.states.clone();
            assert!(crate::clock::counting(&v) && !crate::clock::count_on(&mut v));
        }
        assert!(started.elapsed().as_secs_f64() < 100_000.0 / 60.0 / 100.0);
        with_services(|services| {
            assert_eq!(step_frames(&mut w, services, &[], 1), Step::Same);
            assert_eq!(w.clock.ticks, 0);
            assert_eq!(step_frames(&mut w, services, &[], 1), Step::Drew);
            assert_eq!((w.clock.ticks, w.clock.delta_time), (1, 136));
        });
    }

    /// A tick that ends in gameplay with no fade running and its frame already counted (the state changed by a tick
    /// that counted its frame at its end) waits for no frame: the next tick runs in the same frame, with no time
    /// passed; the tick after counts none.
    #[test]
    fn a_tick_with_nothing_to_wait_for_runs_the_next_at_once() {
        let mut w = World::default();
        w.states.game_state = GameState::MapEvent;
        w.fade.status = 1;
        with_services(|services| {
            assert_eq!(step_frames(&mut w, services, &[], 1), Step::Drew);
        });
        assert_eq!(w.states.game_state, GameState::MainMenu);
        assert_eq!(w.clock.ticks, 2, "the title's first tick in the same frame");
        assert_eq!(w.clock.delta_time, 0);
    }

    #[test]
    fn record_names_from_the_file_table() {
        let mut data = crate::GameData::default();
        data.files = vec![
            FileInfo::default(),
            FileInfo { folder: "1ST".into(), name: "2ZANKO_E".into(), kind: PICTURE.into(), size: 0 },
            FileInfo { folder: "1ST".into(), name: "BODYPROG.BIN".into(), kind: "BIN".into(), size: 0 },
        ];
        let w = World::new(Arc::new(data));
        assert_eq!(w.data.record_name(1), "pictures/1ST-2ZANKO_E");
        assert_eq!(w.data.record_name(2), "files/1ST-BODYPROG");
        assert_eq!(w.data.record_name(99), "files/file-99");
    }

    /// Runs `f` with services that load nothing from disk.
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

    /// The frame that finishes a logo's tick makes the warm reset check after the state's function,
    /// as the main pass does: after the KCET logo (the state now the intro, not barred) the hold is cleared with
    /// Select and Start not held.
    #[test]
    fn the_own_loop_tick_rest_checks_the_warm_reset() {
        let mut w = World::default();
        w.states.game_state = GameState::MovieIntro;
        w.states.reset_hold = 50;
        w.clock.own_loop_ended = true;
        // A fade running: the tick's end has a frame to wait for (no next tick in this frame).
        w.fade.status = 7;
        with_services(|services| {
            assert_eq!(step_frames(&mut w, services, &[], 1), Step::Same);
        });
        assert_eq!(w.states.reset_hold, 0, "the hold cleared in the tick's rest");
        assert!(!w.clock.own_loop_ended);
    }

    /// A movie as its own loop (the intro's, with no record): the frame its state begins it is the tick's top and the
    /// state's call, the tick then held (the fade not moved); the next frames run only the player, which ends it
    /// after the game's own waits (its record came in empty), and the held tick goes on in that frame: the state's
    /// function from its call (the title) and the tick's rest (the fade moved), no second tick top; the next frame is
    /// the title's own tick.
    #[test]
    fn a_movie_runs_as_its_own_loop() {
        let mut w = World::default();
        w.states.game_state = GameState::MovieIntro;
        crate::start_fade(&mut w, false, 4096);
        let status = w.fade.status;
        with_services(|services| {
            assert_eq!(step_frames(&mut w, services, &[], 1), Step::Drew);
            assert!(screens::movie_on(&w) && w.clock.finish_held, "begun, the tick held");
            assert_eq!((w.clock.ticks, w.fade.status), (1, status), "the tick's top, no fade moved");
            services.loads.settle();
            for _ in 0..screens::MOVIE_START_WAITS {
                assert_eq!(step_frames(&mut w, services, &[], 1), Step::Drew);
                assert!(screens::movie_on(&w) && w.clock.ticks == 1, "the game's own waits before the movie's stream");
            }
            assert_eq!(step_frames(&mut w, services, &[], 1), Step::Drew);
            assert_eq!(w.states.game_state, GameState::MainMenu);
            assert!(!screens::movie_on(&w) && !screens::movie_ended(&w) && !w.clock.finish_held);
            assert_eq!(w.clock.ticks, 1, "no tick top in the frame the movie ends");
            assert_ne!(w.fade.status, status, "the fade moved by the tick's rest in the frame the movie ends");
            step_frames(&mut w, services, &[], 1);
            assert_eq!(w.clock.ticks, 2, "the next frame is the title's tick");
        });
    }

    /// The first state's wait for its loads begins in the frame that sees the fade-out: vibration pattern 0 and its
    /// update in that frame, before its first frame passes; the next frames do not begin it again.
    #[test]
    fn the_load_wait_begins_in_the_faded_out_frame() {
        let mut w = World::default();
        w.states.game_state = GameState::Init;
        w.states.steps[0] = 3;
        w.fade.status = init::FADED_OUT;
        let mut begun = World::default();
        crate::input::start_pattern(&mut begun, 0);
        crate::input::update_vibration(&mut begun);
        with_services(|services| {
            init::run(&mut w, services);
            assert_eq!(w.clock.load_wait, LoadWait::Begun);
            assert!(w.files.waiting, "the wait begun in the faded-out frame");
            assert_eq!(w.vibration, begun.vibration, "pattern 0 and its update in the faded-out frame");
            // The next frame: the queue empty, the wait ends (pattern 1) without pattern 0 again.
            init::run(&mut w, services);
            assert_eq!(w.clock.load_wait, LoadWait::Emptied);
            crate::input::start_pattern(&mut begun, 1);
            assert_eq!(w.vibration, begun.vibration, "not begun again; pattern 1 as it ends");
        });
    }

    /// Decision F: the first state asks the base banks one at a time, each once the sound is idle, and keeps no length
    /// for them; with each load in by the next frame, the frames from the first bank's ask to the step after them are
    /// the sound's own looks only. The Konami logo's picture is the number its request returned.
    #[test]
    fn init_asks_the_banks_with_no_length() {
        let mut data = crate::GameData::default();
        data.base_sound_tasks = vec![160, 162];
        let mut w = World::new(Arc::new(data));
        w.states.boot.step = screens::BootStep::Done;
        w.states.game_state = GameState::Init;
        w.states.steps[0] = 1;
        // The save list, read at once, seen already by Init's first frame (its screen step): no change comes now.
        w.save_list.seen = 1;
        w.sound.requests.recording = true;
        let mut asked = Vec::new();
        with_services(|services| {
            for frame in 1..=600 {
                services.loads.settle();
                let made = w.sound.requests.made.len();
                step_frames(&mut w, services, &[], 1);
                if w.sound.requests.made.len() > made {
                    asked.push(frame);
                }
                if w.states.steps[0] == 3 {
                    break;
                }
            }
        });
        // The bank's own steps, one a main pass (pick, close, ask, open once in), the sound seen idle by the pass
        // after: the next bank asked at frame 5, with no frames kept for the load. The first frame takes two passes:
        // the first tick's end finds a frame passed since the count before (the game's start), enough for gameplay's
        // least 1 with no fade running, so the next tick runs at once.
        assert_eq!(asked, vec![1, 5]);
        assert_eq!(w.sound.requests.made, vec![160, 162]);
        assert_eq!(w.states.steps[0], 3, "the banks, then the font and the Konami logo asked");
        let asked_by_init = w.files.asked;
        assert_eq!(w.logos.konami_picture, Some(asked_by_init - 1), "the Konami logo's request, the last asked");
    }

    /// The save list's change while the first state asks its banks (the original's save list update sets the state's
    /// lower step counters to 0; Version 1 the same: reference/v1/native/src/core/game_states.rs:59-86 with
    /// save/list.rs:369-371): the bank counter goes back to 0, so the first bank is asked again once the sound is
    /// idle, then the next.
    #[test]
    fn a_save_list_change_asks_the_banks_again() {
        let mut data = crate::GameData::default();
        data.base_sound_tasks = vec![160, 162];
        let mut w = World::new(Arc::new(data));
        w.states.boot.step = screens::BootStep::Done;
        w.states.game_state = GameState::Init;
        w.states.steps[0] = 1;
        w.sound.requests.recording = true;
        with_services(|services| {
            // Frame 1 asks 160, and its look at the list sees the read's finish (its first change): the counter to 0.
            services.loads.settle();
            step_frames(&mut w, services, &[], 1);
            assert_eq!(w.states.steps, [1, 0, 0]);
            for _ in 0..40 {
                services.loads.settle();
                step_frames(&mut w, services, &[], 1);
                if w.states.steps[0] == 3 {
                    break;
                }
            }
        });
        assert_eq!(w.sound.requests.made, vec![160, 160, 162]);
    }

    /// The main pass's hand-over and music flags (decisions PLAYLOOP (d), CHUNKWAIT): a tick that starts clears the
    /// music's flags and begins the hand-over afresh before the state's function; a frame resuming a held tick does
    /// neither, so what the held tick handed over before its wait is kept. A game state not in part 2 leads back to
    /// the title.
    #[test]
    fn the_pass_begins_the_hand_over() {
        for resumed in [false, true] {
            let mut w = World::default();
            w.states.game_state = GameState::MapEvent;
            w.sound.requests.music_flags = 64;
            w.clock.finish_held = resumed;
            // A fade running: the tick's end has a frame to wait for (no next tick in this frame).
            w.fade.status = 7;
            with_services(|services| {
                // What the tick handed over before its wait (the motion blur's ask).
                services.scene.blur = Some(engine::scene::Blur { level: 127 });
                assert_eq!(step_frames(&mut w, services, &[], 1), Step::Drew);
                assert_eq!(services.scene.blur.is_some(), resumed, "kept only on a resumed tick (resumed {resumed})");
            });
            assert_eq!(w.sound.requests.music_flags, if resumed { 64 } else { 0 });
            assert_eq!(w.states.game_state, GameState::MainMenu);
        }
    }
}
