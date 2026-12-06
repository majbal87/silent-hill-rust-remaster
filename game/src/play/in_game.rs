// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The in-game frame, in the translation's order (game_states.rs:93-178): the fade-in on the map's first frame; the
//! play state's frame (gameplay with the world's time, any other with the world stopped); the loading's end tested;
//! the map's world objects, the cutscene borders and the music; then, unless the music is paused for a load, the
//! collision triggers near Harry, the camera, the map's step after it, Harry, the light, the particles, Harry drawn and his
//! attack (not checked yet, run, then ended if it did not attack), the characters appearing and moving, the effects,
//! the chunks chosen and the world drawn.
//!
//! The world's drawing waits for a chunk the camera needs now (decision CHUNKWAIT): the tick is held on the frames it
//! waits, and on a held frame the in-game frame resumes at that wait (`clock::waiting_in_tick`) with none of its
//! logic run again; once no chunk is needed, the chunks are drawn and the frame ends.
//!
//! The event movie, once begun by the play state, runs as its own loop (screens/movie.rs), the in-game frame held at
//! the play state; on the frame it ends the frame goes on from the play state (its head not run again, the world
//! stopped), and the step after counts the movie's frames.

use engine::Services;

use super::{MUSIC_FLAG_6, MUSIC_PAUSE, SESSION_NO_ENEMY_SPAWN, play_states};
use crate::input::demo;
use crate::{
    PlayState, World, camera, chars, clock, combat, effects, environment, events, fade, frame, harry, input, map, maps, screens, sound,
    states,
};

/// The fade-in's speed on the map's first frame (3, Q12 a second).
const FADE_IN_SPEED: i32 = 3 << 12;
/// The least frames a step in gameplay (game_states.rs:106).
const LEAST_FRAMES: i32 = 2;
/// The map with no particle system of its own (game_states.rs:24, :151).
const LAST_MAP: i32 = 42;
/// Harry's fade when drawn: the game's timer at his drawing, 0 for Harry on the opening's maps (only later maps' own
/// code changes a character's).
const HARRY_FADE: i16 = 0;

/// One frame of the map being played.
pub(crate) fn in_game(w: &mut World, s: &mut Services<'_>) {
    if clock::waiting_in_tick(w) {
        if !maps::event_waits_for_loads(w) {
            // A frame resuming the held tick: only the wait for the chunk the camera needs now, then the frame's end.
            draw_world_after_wait(w, s);
            return;
        }
        // The running event's wait for the file queue inside its function: once over, the rest of its tick.
        if !maps::resume_event(w, s) {
            return;
        }
        after_play_state(w, s);
    } else if screens::movie_ended(w) {
        // The event movie has ended: the frame goes on from the play state that began it (its head not run again,
        // the world stopped).
        w.clock.delta_time = 0;
        world_stopped(w, s);
    } else {
        head(w, s);
    }
    // The movie begun: nothing more of the frame until it ends. An event waiting inside the tick: the rest once its
    // wait is over.
    if screens::movie_on(w) || clock::waiting_in_tick(w) {
        return;
    }
    // While an attract demo plays, the step's random seed (kept at the frame's head) is put back before each part of
    // the frame and moved on at its end (game_states.rs:98-173); without a demo these do nothing.
    demo::restore_frame_seed(w);
    called("map::chunks_loaded");
    w.play.loading_done = fade::faded_out(w) && map::chunks_loaded(w, s);
    if w.sound.requests.music_flags & MUSIC_PAUSE == 0 {
        called("maps::update_world_objects");
        maps::update_world_objects(w, s);
    }
    called("events::update_borders");
    events::update_borders(w, s);
    called("sound::requests::update_music");
    sound::requests::update_music(w, s);
    demo::restore_frame_seed(w);
    if w.sound.requests.music_flags & MUSIC_PAUSE != 0 {
        return;
    }
    called("physics::find_near_harry");
    find_triggers_near_harry(w);
    called("camera::follow_harry");
    camera::follow_harry(w, s);
    called("maps::after_camera");
    maps::after_camera(w, s);
    demo::restore_frame_seed(w);
    called("harry::update");
    harry::update(w, s);
    demo::restore_frame_seed(w);
    called("environment::environment_update");
    environment::environment_update(w);
    if w.save.map != LAST_MAP {
        called("maps::particles");
        maps::particles(w, s);
    }
    demo::restore_frame_seed(w);
    if w.harry.anim.visible {
        called("chars::draw_harry");
        chars::draw_harry(w, s, HARRY_FADE);
        // Harry's attack (game_states.rs:158-160): not checked yet this frame, run, then ended if it did not attack.
        called("combat::clear_harry_attack_checked");
        combat::clear_harry_attack_checked(w);
        called("harry::update_attack");
        harry::update_attack(w, s);
        called("combat::check_harry_attack_unless_checked");
        combat::check_harry_attack_unless_checked(w);
    }
    demo::restore_frame_seed(w);
    // Only the spawn points out of sight, beyond 20 metres (each frame of play), of the enemies the save has alive.
    let (difficulty, no_enemy_spawn) = (w.save.difficulty, w.play.session_flags & SESSION_NO_ENEMY_SPAWN != 0);
    called("chars::spawn_nearby");
    chars::spawn_nearby(w, true, difficulty, no_enemy_spawn);
    // The characters' frame begins by keeping the seed anew (Version 1's actor/common.rs:587-588).
    demo::keep_frame_seed(w);
    called("chars::update");
    chars::update(w, s);
    called("effects::update");
    effects::update(w, s);
    called("map::choose_chunks");
    map::choose_chunks(w, s);
    called("map::draw_world_objects");
    map::draw_world_objects(w);
    draw_world_after_wait(w, s);
}

/// The frame's head: the map's first frames, Harry dead back to gameplay, the time step kept, then the play state.
/// (First of all, while an attract demo plays, the step's random seed is kept.)
fn head(w: &mut World, s: &mut Services<'_>) {
    demo::keep_frame_seed(w);
    if w.states.steps[0] == 0 {
        fade::start_fade_in(w);
        w.fade.speed = FADE_IN_SPEED;
        w.states.steps[0] = 1;
    }
    if w.states.steps[0] == 1 {
        sound::radio::reset(w);
        called("map::update_room");
        map::update_room(w, s);
        input::start_pattern(w, 1);
        w.clock.min_frames = LEAST_FRAMES;
        w.states.steps[0] = w.states.steps[0].wrapping_add(1);
        w.sound.requests.music_flags |= MUSIC_FLAG_6;
    }
    if w.states.play_state != PlayState::Gameplay && w.harry.health <= 0 {
        states::set_play_state(w, PlayState::Gameplay);
    }
    let delta = w.clock.delta_time;
    w.play.delta_time_kept = if delta != 0 { delta } else { w.clock.delta_time_raw };
    if w.states.play_state == PlayState::Gameplay {
        w.play.message_set = 0;
        called("gameplay");
        play_states::run(w, s, PlayState::Gameplay);
    } else {
        w.clock.delta_time = 0;
        world_stopped(w, s);
    }
}

/// A play state other than gameplay, the world's time stopped (a menu, a message or an event has the screen); once it
/// has ended in gameplay, the triggers with no button events and the play state they ask for.
fn world_stopped(w: &mut World, s: &mut Services<'_>) {
    called("play state");
    play_states::run(w, s, w.states.play_state);
    // An event waiting inside the tick (its wait for the file queue): the rest once the wait is over.
    if !clock::waiting_in_tick(w) {
        after_play_state(w, s);
    }
}

/// After the play state's function with the world stopped: once it has ended in gameplay, the triggers with no button
/// events and the play state they ask for.
fn after_play_state(w: &mut World, s: &mut Services<'_>) {
    if w.states.play_state == PlayState::Gameplay {
        called("events::run_triggers no_button");
        events::run_triggers(w, s, true);
        if let Some(state) = w.play.event_play_state {
            states::set_play_state(w, state);
        }
    }
}

/// The running map's collision triggers within 16 metres of Harry gathered for the frame's moves (triggers.rs:128-135).
fn find_triggers_near_harry(w: &mut World) {
    let [x, _, z] = w.harry.position;
    let triggers = w.data.maps.map(&w.map.name).map(|m| m.triggers.as_slice()).unwrap_or_default();
    w.map.physics.find_near(x, z, triggers);
}

/// The frame's end (game_states.rs:166-168, gfx/world.rs:37-43): while a chunk the camera needs now is not in, the
/// chunks chosen again and the wait for the file queue, the tick held on its frames; once none is needed, the chunks
/// drawn and the screen effects; last, while an attract demo plays, the step's random seed moved on.
fn draw_world_after_wait(w: &mut World, s: &mut Services<'_>) {
    loop {
        if clock::waiting_in_tick(w) && !frame::wait_for_loads(w, s) {
            return;
        }
        if !map::chunk_needed_now(w) {
            break;
        }
        called("map::choose_chunks");
        map::choose_chunks(w, s);
        if !frame::wait_for_loads(w, s) {
            return;
        }
    }
    called("map::draw_world_chunks");
    map::draw_world_chunks(w);
    // The screen effects' rule half: the light's lens flare placed, then its shine on water.
    effects::flare::place(w);
    demo::advance_frame_seed(w);
}

/// The frame's calls, recorded in the tests (their order checked); nothing outside them.
#[cfg(test)]
thread_local! {
    pub(super) static CALLS: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Records the call `what` in the tests.
pub(super) fn called(_what: &'static str) {
    #[cfg(test)]
    CALLS.with(|c| c.borrow_mut().push(_what));
}

#[cfg(test)]
pub(super) mod tests {
    use std::path::Path;

    use engine::controller::{Buttons, PadFrame};

    use super::*;
    use crate::chars::testing::{data, folder, load_chunk, with_services};
    use crate::environment::FLASHLIGHT_ALLOWED;

    /// A world on map0_s00 in the game, past its first frames, Harry standing at full health with his bones, the
    /// frame's time step 136 (two frames).
    pub fn world() -> World {
        let mut w = crate::chars::testing::world(data());
        w.harry.bones.fit(20);
        with_services(Path::new("/nonexistent"), |s| crate::harry::reset_state(&mut w, s));
        w.harry.health = 100 << 12;
        w.states.game_state = crate::GameState::InGame;
        w.states.steps[0] = 2;
        w.clock.delta_time = 136;
        w.clock.delta_time_raw = 136;
        w
    }

    /// The calls of one in_game frame on `w`.
    pub fn calls(w: &mut World) -> Vec<&'static str> {
        CALLS.with(|c| c.borrow_mut().clear());
        with_services(Path::new("/nonexistent"), |s| in_game(w, s));
        CALLS.with(|c| c.borrow().clone())
    }

    fn at(calls: &[&str], call: &str) -> usize {
        calls.iter().position(|c| *c == call).unwrap_or_else(|| panic!("{call} not called: {calls:?}"))
    }

    /// One gameplay frame calls each system in the translation's order (game_states.rs:125-177); by decision BLOOD the
    /// effects' frame once, after the characters' and before the chunks are chosen.
    #[test]
    fn the_frame_calls_in_the_games_order() {
        let mut w = world();
        w.harry.anim.visible = true;
        let calls = calls(&mut w);
        assert_eq!(
            calls,
            [
                "gameplay",
                "events::run_triggers",
                "map::chunks_loaded",
                "maps::update_world_objects",
                "events::update_borders",
                "sound::requests::update_music",
                "physics::find_near_harry",
                "camera::follow_harry",
                "maps::after_camera",
                "harry::update",
                "environment::environment_update",
                "maps::particles",
                "chars::draw_harry",
                "combat::clear_harry_attack_checked",
                "harry::update_attack",
                "combat::check_harry_attack_unless_checked",
                "chars::spawn_nearby",
                "chars::update",
                "effects::update",
                "map::choose_chunks",
                "map::draw_world_objects",
                "map::draw_world_chunks",
            ]
        );
        assert_eq!(calls.iter().filter(|c| **c == "effects::update").count(), 1);
        assert!(at(&calls, "chars::update") < at(&calls, "effects::update"));
        assert!(at(&calls, "effects::update") < at(&calls, "map::choose_chunks"));
        // Harry hidden: not drawn, no attack; the last map: no particles.
        w.harry.anim.visible = false;
        w.save.map = LAST_MAP;
        let calls = super::tests::calls(&mut w);
        assert!(!calls.contains(&"chars::draw_harry") && !calls.contains(&"maps::particles"));
        assert!(!calls.contains(&"harry::update_attack"));
    }

    /// The map's first frame: the fade-in at speed 3 begun, then (in the same frame) the room, vibration pattern 1, the
    /// least frames in gameplay set to 2 and the music's flag 6; the next frame does neither again.
    #[test]
    fn the_first_frame_fades_in_and_sets_the_least_frames() {
        let mut w = world();
        w.states.steps[0] = 0;
        let mut want = World::default();
        crate::fade::start_fade_in(&mut want);
        crate::input::start_pattern(&mut want, 1);
        let calls = calls(&mut w);
        assert_eq!(calls[0], "map::update_room");
        assert_eq!((w.fade.status, w.fade.speed), (want.fade.status, 3 << 12));
        assert_eq!(w.vibration, want.vibration);
        assert_eq!((w.states.steps[0], w.clock.min_frames), (2, 2));
        assert_eq!(w.sound.requests.music_flags & MUSIC_FLAG_6, MUSIC_FLAG_6);
        assert!(!super::tests::calls(&mut w).contains(&"map::update_room"));
    }

    /// The frame's time step kept (the raw one when it is 0); outside gameplay the world's time is 0, and once the play
    /// state has ended in gameplay the triggers run with no button events, the play state they ask for set at once.
    #[test]
    fn outside_gameplay_the_world_stops() {
        // The pause, ending with its button this frame.
        let unpause = |w: &mut World| {
            w.states.play_state = crate::PlayState::Paused;
            w.options.controls[10] = Buttons::START;
            crate::input::read(w, &[PadFrame::default()]);
            crate::input::read(w, &[PadFrame { buttons: Buttons::START, ..PadFrame::default() }]);
        };
        let mut w = world();
        unpause(&mut w);
        let calls = calls(&mut w);
        assert_eq!(w.play.delta_time_kept, 136);
        assert_eq!(w.clock.delta_time, 0);
        assert_eq!(&calls[..2], ["play state", "events::run_triggers no_button"]);
        assert_eq!(w.states.play_state, crate::PlayState::Gameplay);
        w.clock.delta_time = 0;
        w.clock.delta_time_raw = 68;
        super::tests::calls(&mut w);
        assert_eq!(w.play.delta_time_kept, 68);
        // An event asking for a play state when the other ends: the event's play state at once.
        let mut w = crate::events::testing::world(crate::events::testing::map0_s00());
        w.harry.bones.fit(20);
        with_services(Path::new("/nonexistent"), |s| crate::harry::reset_state(&mut w, s));
        (w.harry.health, w.states.game_state, w.states.steps[0]) = (100 << 12, crate::GameState::InGame, 2);
        unpause(&mut w);
        super::tests::calls(&mut w);
        assert_eq!(w.states.play_state, crate::PlayState::EventCall);
    }

    /// Gameplay's triggers run with no button events while Harry is hit (his attack received not -1), with them
    /// while he is not.
    #[test]
    fn gameplay_triggers_by_the_attack_received() {
        let mut w = world();
        // No time step: Harry's frame (his damage taken) does not run.
        (w.clock.delta_time, w.clock.delta_time_raw) = (0, 0);
        w.harry.attack_received = 3;
        assert_eq!(calls(&mut w)[1], "events::run_triggers no_button");
        w.harry.attack_received = -1;
        assert_eq!(calls(&mut w)[1], "events::run_triggers");
    }

    /// A play state other than gameplay with Harry dead: back to gameplay first.
    #[test]
    fn harry_dead_back_to_gameplay() {
        let mut w = world();
        w.harry.health = 0;
        w.states.play_state = crate::PlayState::ReadMessage;
        let calls = calls(&mut w);
        assert_eq!(calls[0], "gameplay");
        assert_eq!(w.states.play_state, crate::PlayState::Gameplay);
    }

    /// The music paused (a load begun): the frame ends after the music, the map's world objects not updated.
    #[test]
    fn the_music_pause_ends_the_frame() {
        let mut w = world();
        w.sound.requests.music_flags = MUSIC_PAUSE;
        let calls = calls(&mut w);
        assert_eq!(calls.last(), Some(&"sound::requests::update_music"));
        assert!(!calls.contains(&"maps::update_world_objects"));
    }

    /// The flashlight button in gameplay where the light's look allows it toggles it and the save's toggle.
    #[test]
    fn the_light_button_toggles_the_flashlight() {
        let mut w = world();
        w.options.controls[5] = Buttons::SELECT;
        w.environment.current.preset.flags = FLASHLIGHT_ALLOWED;
        crate::input::read(&mut w, &[PadFrame { buttons: Buttons::SELECT, ..PadFrame::default() }]);
        let (on, toggles) = (w.environment.flashlight_on, w.save.item_toggles);
        calls(&mut w);
        assert_ne!((w.environment.flashlight_on, w.save.item_toggles), (on, toggles));
    }

    /// Decision CHUNKWAIT through the main pass: a frame whose chunk the camera needs now is not in holds its tick
    /// (its picture shown again, no time step, no tick counted); the held frames run none of the frame's logic again,
    /// keep what the step handed over before its wait (the hand-over not begun again) and clear no music flag; the
    /// frame the chunk is in shows the chunks and ends the pass, and the next tick runs in it with the held frames
    /// counted.
    #[test]
    fn a_needed_chunk_holds_the_tick() {
        let dir = folder("in-game-chunk-wait");
        let mut w = world();
        // The chunk asked and in once, then dropped and asked again: needed now and not in.
        let mut pace = engine::pace::Pace::counted();
        let mut loads = engine::loads::Loads::new(&dir);
        let mut canvas = engine::draw2d::Canvas::new(crate::FIRST_SCREEN);
        let mut textures = engine::draw2d::Textures::new();
        let mut settings = engine::settings::Settings::open(Path::new("/nonexistent/settings.txt"));
        let mut saves = engine::save_files::Saves::none();
        let mut scene = engine::scene::Frame::default();
        let mut s = Services {
            pace: &mut pace,
            loads: &mut loads,
            canvas: &mut canvas,
            textures: &mut textures,
            scene: &mut scene,
            mixer: None,
            settings: &mut settings,
            saves: &mut saves,
        };
        load_chunk(&mut w, &mut s, &dir);
        crate::map::reset_map(&mut w, &mut s);
        crate::map::set_map(&mut w, &mut s, 0);
        let [x, _, z] = w.harry.position;
        crate::map::keep_loaded(&mut w, &mut s, x, z, x, z);
        assert!(crate::map::chunk_needed_now(&w), "the test chunk needed now");
        w.clock.min_frames = 1;
        let (mut held, mut steps, mut frames_after, mut kept) = (0, Vec::new(), None, engine::scene::Frame::default());
        for frame in 0..400 {
            s.pace.wait_frame();
            s.loads.settle();
            CALLS.with(|c| c.borrow_mut().clear());
            let ticks = w.clock.ticks;
            if frame > 0 {
                w.sound.requests.music_flags |= 1 << 10;
            }
            let step = crate::frame::step(&mut w, &mut s, &[]);
            let calls = CALLS.with(|c| c.borrow().clone());
            steps.push(step);
            if frame == 0 {
                assert_eq!(step, crate::Step::Same, "the first frame holds: {calls:?}");
                assert!(calls.contains(&"camera::follow_harry"));
                // What the step handed before its wait (the motion blur's): kept through the held frames.
                crate::effects::motion_blur(&mut w, &mut s, 1);
                kept = s.scene.clone();
                continue;
            }
            if step == crate::Step::Same {
                held += 1;
                assert_eq!(*s.scene, kept, "the step's hand-over kept on a held frame");
                assert!(s.canvas.draws().is_empty(), "nothing handed to the canvas on a held frame");
                assert_eq!(w.clock.ticks, ticks, "no tick on a held frame");
                assert!(calls.iter().all(|c| *c == "map::choose_chunks"), "only the wait on a held frame: {calls:?}");
                assert_ne!(w.sound.requests.music_flags & 1 << 10, 0, "no music flag cleared on a held frame");
                continue;
            }
            assert!(frames_after.is_none());
            assert_eq!(calls.first(), Some(&"map::draw_world_chunks"), "the chunks drawn as the wait ends");
            assert!(!crate::map::chunk_needed_now(&w));
            // The held tick ends in gameplay with no fade running and frames enough: the next tick at once, in the
            // same frame (its scene begun anew), its step the frames since the last count (the held ones), at most 4.
            assert_eq!(calls.iter().filter(|c| **c == "gameplay").count(), 1, "the next tick in the same frame: {calls:?}");
            assert_eq!(w.clock.ticks, ticks.wrapping_add(1));
            assert_eq!(w.clock.uncapped_frames as usize, held + 2);
            frames_after = Some(frame);
            break;
        }
        assert!(frames_after.is_some() && held > 0, "the wait ended after held frames: {steps:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The event movie as its own loop, through the main pass: the frame the movie state finds the loading done is
    /// a tick whose in_game calls only the play state, which begins the movie (vibration pattern 0) and holds the
    /// tick; each frame after runs only the movie's player (no tick, no in_game call, the fade not moved), its
    /// controller read at each of its frames (the skip pressed at the frame after its first frame: it stops there with
    /// no hold, the screen cleared at the next frame, the movie ended at the one after); on the frame it ends the frame goes on from the play state
    /// (the triggers with no button events and the rest of the frame, once, in order) and the tick's rest; the step
    /// after counts every frame the movie took.
    #[test]
    fn the_movie_runs_as_its_own_loop() {
        use crate::play::RunningEvent;
        use crate::play::play_states::MOVIE_READY;
        use crate::records::movies::{CHERYL_SPOTTED, MovieFrame, MoviePicture, MovieRecord};
        use engine::named::write_record;

        let dir = std::env::temp_dir().join(format!("sh-in-game-movie-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let frame = |number, show| MovieFrame { number, show, width: 2, height: 2 };
        let frames: Vec<MovieFrame> = (0..20).map(|n| frame(n + 1, 2 * n)).collect();
        let mut record = MovieRecord { hold: 6, frames, ..MovieRecord::default() };
        write_record(&dir, CHERYL_SPOTTED, &mut record).unwrap();
        for place in 0..20 {
            let mut picture = MoviePicture { rgb: zstd::bulk::compress(&[place as u8; 12], 3).unwrap() };
            write_record(&dir, &MoviePicture::name(CHERYL_SPOTTED, place), &mut picture).unwrap();
        }
        let mut w = world();
        w.play.event = Some(RunningEvent { done_flag: 43, ..RunningEvent::default() });
        w.play.event_parameter = 16;
        crate::states::set_play_state(&mut w, PlayState::Movie);
        (w.states.play_steps[0], w.play.loading_done) = (MOVIE_READY, true);
        w.options.controls[2] = Buttons::START;
        let mut pace = engine::pace::Pace::counted();
        let mut loads = engine::loads::Loads::new(&dir);
        let mut canvas = engine::draw2d::Canvas::new(crate::FIRST_SCREEN);
        let mut textures = engine::draw2d::Textures::new();
        let mut settings = engine::settings::Settings::open(Path::new("/nonexistent/settings.txt"));
        let mut saves = engine::save_files::Saves::none();
        let mut scene = engine::scene::Frame::default();
        let mut s = Services {
            pace: &mut pace,
            loads: &mut loads,
            canvas: &mut canvas,
            textures: &mut textures,
            scene: &mut scene,
            mixer: None,
            settings: &mut settings,
            saves: &mut saves,
        };
        let counted_before = w.clock.counted_at;
        let (mut pressed, mut ended, mut first_shown) = (None, None, None);
        for frame in 0..60 {
            s.pace.wait_frame();
            s.loads.settle();
            s.canvas.begin();
            CALLS.with(|c| c.borrow_mut().clear());
            let (ticks, fade) = (w.clock.ticks, (w.fade.status, w.fade.progress));
            // The skip pressed at the frame after the movie's first frame is shown.
            let press = pressed.is_none() && w.movie.playing && w.movie.taken.is_some();
            let pads = [PadFrame { buttons: if press { Buttons::START } else { Buttons::NONE }, ..PadFrame::default() }];
            let step = crate::frame::step(&mut w, &mut s, &pads);
            let calls = CALLS.with(|c| c.borrow().clone());
            assert_eq!(step, crate::Step::Drew);
            if press {
                pressed = Some(frame);
            }
            if frame == 0 {
                assert_eq!(calls, ["play state"], "the first frame: its head, then only the play state");
                assert_eq!(w.clock.ticks, ticks.wrapping_add(1));
                assert!(crate::screens::movie_on(&w) && w.clock.finish_held, "the movie begun, the tick held");
                continue;
            }
            if crate::screens::movie_on(&w) {
                assert!(calls.is_empty(), "only the player on frame {frame}: {calls:?}");
                assert_eq!(w.clock.ticks, ticks, "no tick on frame {frame}");
                assert_eq!((w.fade.status, w.fade.progress), fade, "the fade not moved on frame {frame}");
                assert!(s.canvas.draws().iter().any(|d| d.kind == crate::fade::kinds::CLEAR), "the movie's own frame drawn on frame {frame}");
                if w.movie.playing && first_shown.is_none() {
                    first_shown = Some(frame);
                }
                continue;
            }
            assert_eq!(&calls[..3], ["play state", "events::run_triggers no_button", "map::chunks_loaded"]);
            assert!(calls.contains(&"camera::follow_harry") && calls.contains(&"harry::update"));
            assert!(crate::events::story_flag(&w, 43));
            // The held tick ends in gameplay with no fade running, every frame since the count before the movie
            // counted at its end: the next tick at once in the same frame with that step, at most 4.
            assert_eq!(w.clock.ticks, ticks.wrapping_add(1), "the next tick in the frame the movie ends");
            assert_eq!((w.clock.frames, w.clock.uncapped_frames as u64), (4, w.clock.passed - counted_before));
            ended = Some(frame);
            break;
        }
        let (pressed, ended) = (pressed.expect("the skip pressed"), ended.expect("the movie ended"));
        // Its first frame shown on the frame its record comes in, the one after the frame that began it.
        assert_eq!(first_shown, Some(1 + crate::screens::MOVIE_START_WAITS as u64));
        assert_eq!(ended, pressed + 2, "the skip read and the movie stopped, the screen cleared, ended");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
