// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The map map7_s00's own code: the hospital's last visit, before the elevator down.
//!
//! The story here: Lisa's scene after her film (her pleas along its track, Harry's answers, her leaving by the door;
//! after it the hum from the basement is heard), then the elevator's scene (the doors opening, "I'm being summoned...",
//! Harry walking in slowed down while the doors close, the picture leaving a trail). The place's world objects: the
//! elevator's six door halves and the save point, the hum's loudness following the scenes.
//!
//! Facts: Version 2's maps/map7_s00.rs and Version 1's (their maths, branches, order and values); the place's file on
//! the player's disc (its event table's five functions, the voice commands, the sound places and the door halves'
//! names; docs/notes/nowhere-first.md).
//!
//! The trail is the game's own frame operation (`engine::scene::Feedback`), asked step by step from the elevator's scene
//! through the game's one trail (`effects::draw_trail`), with this place's rectangles as its floor.
//! Who decided it (RULES 4): the rectangles, the half laid, the floor and the darkening are the game's; reading the
//! screen back and keeping the buffer's mask bit (the console's way of telling drawn pixels) is the console's, gone.

use engine::Services;

use crate::anim::cutscene;
use crate::chars;
use crate::environment::Attachment;
use crate::events::{
    self, AnimCommand, BORDERS_SHOWN, FADE_AUTO, FADE_BLACK, FADE_SCREEN_BORDERS, FADE_START, FADE_WAIT, Walker,
    move_camera, look_camera, set_story_flag, story_flag,
};
use crate::files::Asked;
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::{MapState, clear_story_flag, doors, harry_in_chunk, objects};
use crate::maths::{self, Vector};
use crate::play::SESSION_CUTSCENE;
use crate::records::anims::Cutscene;
use crate::sound::requests;
use crate::{PlayState, World, fade, harry, items, map};

/// `x` in 4096ths, as the game writes it (`x * 4096` in single precision, cut toward zero).
const fn q12(x: f32) -> i32 {
    (x * 4096.0) as i32
}

/// `degrees` as an angle (4096 to a turn), the same way.
const fn deg(degrees: f32) -> i16 {
    (degrees / 360.0 * 4096.0) as i32 as i16
}

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// Lisa's film seen (476, cleared for the autosave at her scene's start and set again); her scene over, the hum heard
/// (471); the elevator's scene over (472); a flag set when she says "No." (474) and when the elevator's scene starts
/// (475); flag 219, cleared on entering; the botany book readable (477) once the police station's chalkboard (145) and
/// the chalice (307) were looked at.
const FILM_SEEN: i32 = 476;
const LISA_SCENE_OVER: i32 = 471;
const ELEVATOR_SCENE_OVER: i32 = 472;
const FLAG_474: i32 = 474;
const FLAG_475: i32 = 475;
const FLAG_219: i32 = 219;
const BOTANY_BOOK_READABLE: i32 = 477;
const SEEN_CHALKBOARD: i32 = 145;
const INSPECTED_CHALICE: i32 = 307;
/// The music's story flags: past the elevator (481), its song started once (574).
const FLAG_481: i32 = 481;
const FLAG_574: i32 = 574;

// ---- The code's own values, read from the map's file ----------------------------------------------------------------

/// The voice commands of Lisa's scene and of the elevator's.
const LISA_VOICES: [u16; 23] = [
    4646, 4655, 4583, 4643, 4597, 4612, 4636, 4609, 4600, 4592, 4599, 4584, 4605, 4571, 4645, 4604, 4593, 4624, 4603, 4595,
    4654, 4628, 4601,
];
const ELEVATOR_VOICES: [u16; 6] = [4598, 4588, 4587, 4570, 4608, 576];

/// Lisa's scene's track and its tracks' names.
const LISA_TRACK: &str = "cutscenes/HSPTL6";
const HERO: &[u8] = b"HERO";
const LISA: &[u8] = b"LISA";

/// The hum's place, below the floor (17.8, 2, -139.1), and the door's sounds' place.
const HUM_PLACE: Vector = [72908, 8192, -569753];
const DOOR_SOUND_PLACE: Vector = [59801, -4915, -567296];

/// The elevator doors' halves' model names (the third floor's right and left halves, the first's, the second's).
const DOOR_NAMES: [&str; 6] = ["DR3R_HID", "DR3L_HID", "DR1R_HID", "DR1L_HID", "DR2R_HID", "DR2L_HID"];
/// The save point.
const SAVE_POINT: &str = "PAD_NEAR";
const SAVE_POINT_AT: Vector = [q12(15.63), q12(-0.91), q12(-140.55)];
const SAVE_POINT_TURN: [i16; 3] = [0, deg(-90.0), 0];

/// The hum from the basement, the door opening and closing, the voice stopped.
const HUM_SOUND: i32 = 1640;
const DOOR_OPEN: i32 = 1309;
const DOOR_CLOSE: i32 = 1310;
const STOP_VOICE: i32 = 19;
/// Lisa's kind.
const LISA_KIND: i32 = 32;
/// Songs.
const ROOM_SONGS: i32 = 1;
const SONG_14: i32 = 14;
const SONG_15: i32 = 15;
const SONG_22: i32 = 22;
/// The characters on this place.
const CHARACTERS: &[(i32, chars::Update)] = &[(LISA_KIND, chars::Update::Lisa)];
/// The step Lisa's scene skips to.
const SKIPPED: i32 = 27;
/// The skip button's place in the controls.
const SKIP: usize = 2;

// ---- The place's state ----------------------------------------------------------------------------------------------

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The running track and its reading.
    track: Option<Cutscene>,
    track_read: Option<Asked>,
    loads_wait: bool,
    /// The time on Lisa's scene's timeline (4096ths of a keyframe), or -1.
    cutscene_time: i32,
    /// Where the voice commands have got to.
    voice_line: u8,
    /// The hum's loudness (0 to 1).
    hum: i16,
    /// The elevator doors' halves: their z, the first pair's two then the second's; each pair's speed.
    door_z: [i32; 4],
    door_speed: [i16; 2],
    door_models: [usize; 6],
    save_point: usize,
}

/// The place's name.
pub const NAME: &str = "map7_s00";

/// The place's row in the place table.
pub const PLACE: Place = Place {
    name: NAME,
    start_state: Some(start_map_state),
    init_world_objects: Some(init_world_objects as Hook),
    update_world_objects: Some(update_world_objects as Hook),
    room_music: Some(room_music),
    event: Some(event),
    waits_for_loads: Some(waits_for_loads),
    resume: Some(resume_after_loads),
    characters: CHARACTERS,
    ..NONE
};

/// The place's state as its file is read.
fn start_map_state() -> MapState {
    MapState::Map7S00(Box::default())
}

fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map7S00(_)) {
        w.maps = MapState::Map7S00(Box::default());
    }
    match &mut w.maps {
        MapState::Map7S00(state) => state,
        _ => unreachable!(),
    }
}

// ---- Helpers --------------------------------------------------------------------------------------------------------

fn step(w: &World) -> i32 {
    w.states.play_steps[0]
}

fn next(w: &mut World) {
    crate::next_play_step(w);
}

fn flag(w: &World, f: i32) -> bool {
    story_flag(w, f)
}

fn skip_pressed(w: &World) -> bool {
    crate::xnote::skippable(true);
    w.input.pads.first().is_some_and(|p| p.pressed.any(w.options.controls[SKIP]))
}

fn fade_step(w: &mut World, command: u32, out: bool, kind: i32, speed: i32) {
    events::screen_fade(w, command, out, kind, speed, false);
}

fn say(w: &mut World, s: &mut Services<'_>, message: i32, voices: &[u16]) {
    let line = st(w).voice_line;
    let after = events::show_spoken_message(w, s, message, voices, line);
    st(w).voice_line = after;
}

fn advance(w: &mut World, rate: f32, start: i32, end: i32, clamp: bool, then_next: bool) {
    let time = st(w).cutscene_time;
    let time = events::advance_cutscene_timer(w, time, q12(rate), q12(start as f32), q12(end as f32), clamp, then_next);
    st(w).cutscene_time = time;
}

fn set_animation(w: &mut World, who: Walker, state: i32) {
    events::animate(w, AnimCommand::SetState, who, state, false);
}

/// A random pitch from -8 to 7.
#[cfg_attr(feature = "compare", track_caller)]
fn wavering_pitch(w: &mut World) -> i8 {
    ((w.random.next_15_bits() as u32 % 16) as i32 - 8) as i8
}

fn back_to_auto(w: &mut World, warp: bool) {
    let height = w.view.screen.height as i32;
    w.camera.back_to_auto(warp, height);
}

fn play_door(w: &mut World, s: &mut Services<'_>, sound: i32) {
    requests::play_at(w, s, sound, DOOR_SOUND_PLACE, 128, 0);
}

// ---- The room's music -----------------------------------------------------------------------------------------------

/// The room's music: on entering (`room_song`) the room's song, else Nowhere's layers.
pub fn room_music(w: &mut World, s: &mut Services<'_>, room_song: u32) {
    if room_song != 0 {
        let song = if w.save.room as i32 == 3 {
            SONG_15
        } else if flag(w, FLAG_481) {
            if !flag(w, FLAG_574) {
                set_story_flag(w, FLAG_574);
                ROOM_SONGS
            } else {
                SONG_22
            }
        } else {
            SONG_14
        };
        requests::change_song(w, song);
    } else {
        crate::sound::nowhere::room_music(w, s, room_song);
    }
}

// ---- The event table ------------------------------------------------------------------------------------------------

/// The place's event function `index` (its place in the file's list).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => doors::jammed(w, s),
        1 => doors::locked(w, s),
        2 => {}
        3 => lisa_scene(w, s),
        4 => elevator_scene(w, s),
        _ => {}
    }
}

/// An event waiting for the file queue inside its tick.
pub fn waits_for_loads(w: &World) -> bool {
    matches!(&w.maps, MapState::Map7S00(state) if state.loads_wait)
}

/// The event's wait for the file queue inside its tick; once over, the track taken and the rest of Lisa's first step.
fn after_loads(w: &mut World, s: &mut Services<'_>) -> bool {
    loop {
        if !crate::frame::wait_for_loads(w, s) {
            return false;
        }
        chars::finish_loads(w, s);
        if w.files.length() != 0 {
            continue;
        }
        return true;
    }
}

/// The tick resumed in the wait; true once the event's function has ended.
pub fn resume_after_loads(w: &mut World, s: &mut Services<'_>) -> bool {
    if !after_loads(w, s) {
        return false;
    }
    st(w).loads_wait = false;
    lisa_starts(w, s);
    lisa_follow_track(w, s);
    true
}

// ---- Lisa's scene ---------------------------------------------------------------------------------------------------

/// Where Harry stands as the scene ends.
const AFTER_LISA: (i32, i32) = (q12(17.8), q12(-137.7));

/// The cutscene's first step after its track is in: the light half strength by the door, the borders, Lisa spawned,
/// the hum asked silent, his hands emptied.
fn lisa_starts(w: &mut World, s: &mut Services<'_>) {
    if let Some(asked) = st(w).track_read.take() {
        let track = s.loads.take::<Cutscene>(asked.load);
        st(w).track = track;
    }
    st(w).cutscene_time = 0;
    w.environment.attachment = Attachment {
        strength: q12(0.5) as i16,
        bone: None,
        turn_bone: None,
        place: [q12(18.7), q12(-1.9), q12(-137.8)],
        angles: [deg(-34.0), deg(-100.0), 0],
    };
    w.environment.flare_off = true;
    w.events.borders.step = BORDERS_SHOWN;
    fade::fade_in_default_speed(w);
    w.play.session_flags |= SESSION_CUTSCENE;
    chars::spawn(w, LISA_KIND, 0, q12(17.4), q12(139.1), 0, 3);
    next(w);
    requests::request(w, s, HUM_SOUND);
    st(w).hum = 0;
    items::held::show(w, false);
    harry::empty_hand(w);
}

/// Lisa's scene after her film: Harry frozen, an autosave without the film's flag, her track read; her pleas and his
/// answers (lines 15-37) along the timeline 1-81 at 2.5 and 7.5 keyframes a second; she goes out by the door (its
/// sounds), his lines 38 and 40 along 82-150; the fade. At the end Harry free at (17.8, -137.7), the light back on his
/// chest, the hum at full loudness, flag 471. While the timeline runs Harry and Lisa (until step 18) are on their
/// tracks, the camera on its own; the hum rises to a quarter on steps 1-2, then from step 10 at random to full, played
/// from below the floor. The skip button jumps to its fade from steps 1 to 26.
pub fn lisa_scene(w: &mut World, s: &mut Services<'_>) {
    if step(w) > 0 && step(w) < SKIPPED && skip_pressed(w) {
        crate::set_play_step(w, SKIPPED);
    }
    let now = step(w);
    let lisa = Walker::Character(0);
    match now {
        0 => {
            harry::freeze(w, s);
            clear_story_flag(w, FILM_SEEN);
            crate::saves::autosave(w);
            st(w).voice_line = 0;
            set_story_flag(w, FILM_SEEN);
            let asked = w.files.request_record::<Cutscene>(s.loads, LISA_TRACK);
            st(w).track_read = Some(asked);
            if !after_loads(w, s) {
                st(w).loads_wait = true;
                return;
            }
            lisa_starts(w, s);
        }
        1 => say(w, s, 15, &LISA_VOICES),
        2 => events::wait(w, q12(1.5), false),
        3 | 4 => {
            if now == 3 {
                set_animation(w, Walker::Harry, 135);
                set_animation(w, lisa, 9);
                next(w);
            }
            fade_step(w, FADE_AUTO, false, FADE_BLACK, q12(0.8));
        }
        5 => say(w, s, 16, &LISA_VOICES),
        6 | 7 => {
            if now == 6 {
                set_animation(w, lisa, 14);
                next(w);
            }
            say(w, s, 30, &LISA_VOICES);
            advance(w, 2.5, 1, 44, false, true);
        }
        8 | 9 => {
            if now == 8 {
                set_animation(w, Walker::Harry, 136);
                next(w);
            }
            say(w, s, 30, &LISA_VOICES);
            advance(w, 2.5, 1, 62, true, false);
        }
        10 => {
            events::wait(w, q12(0.4), false);
            advance(w, 2.5, 1, 62, true, false);
        }
        11 | 12 => {
            if now == 11 {
                set_animation(w, lisa, 15);
                set_story_flag(w, FLAG_474);
                next(w);
            }
            say(w, s, 35, &LISA_VOICES);
            events::wait(w, q12(0.5), false);
            advance(w, 2.5, 1, 65, true, false);
        }
        13 | 14 => {
            if now == 13 {
                set_animation(w, Walker::Harry, 137);
                next(w);
            }
            say(w, s, 35, &LISA_VOICES);
            advance(w, 2.5, 1, 65, true, false);
        }
        15..=17 => {
            if now == 15 {
                next(w);
            }
            if now <= 16 {
                set_animation(w, Walker::Harry, 138);
                set_animation(w, lisa, 16);
                next(w);
            }
            advance(w, 7.5, 65, 81, true, true);
            say(w, s, 37, &LISA_VOICES);
        }
        18 | 19 => {
            if now == 18 {
                chars::despawn(w, 0);
                set_animation(w, Walker::Harry, 139);
                w.environment.attachment.place = [q12(16.3), q12(-1.55), q12(-138.6)];
                w.environment.attachment.angles = [-204, 0x2E3, 0];
                play_door(w, s, DOOR_OPEN);
                next(w);
            }
            say(w, s, 37, &LISA_VOICES);
            advance(w, 8.0, 82, 105, true, false);
        }
        20 | 21 => {
            if now == 20 {
                play_door(w, s, DOOR_CLOSE);
                next(w);
            }
            events::wait(w, q12(2.5), false);
        }
        22 => {
            events::show_message(w, s, false, 38, 0, 0, 0, false);
            advance(w, 8.0, 82, 105, true, false);
        }
        23 => advance(w, 8.0, 82, 105, true, true),
        24 | 25 => {
            if now == 24 {
                set_animation(w, Walker::Harry, 51);
                w.environment.attachment.strength = q12(0.6) as i16;
                next(w);
            }
            events::show_message(w, s, false, 40, 0, 0, 0, false);
            advance(w, 6.0, 106, 150, true, false);
        }
        26 => advance(w, 6.0, 106, 150, true, true),
        SKIPPED => fade_step(w, FADE_AUTO, true, FADE_BLACK, 0),
        28 => {
            st(w).cutscene_time = q12(150.0);
            next(w);
        }
        _ => {
            harry::unfreeze(w, s, 1);
            crate::set_play_state(w, PlayState::Gameplay);
            back_to_auto(w, true);
            fade_step(w, FADE_START, false, FADE_SCREEN_BORDERS, 0);
            fade_step(w, FADE_START, false, FADE_BLACK, 0);
            w.environment.flare_off = false;
            w.environment.attachment = Attachment::on_chest();
            set_story_flag(w, LISA_SCENE_OVER);
            chars::despawn(w, 0);
            st(w).cutscene_time = -1;
            requests::request(w, s, STOP_VOICE);
            st(w).hum = q12(1.0) as i16;
            items::held::show(w, true);
            harry::restore_weapon(w);
            w.harry.position[0] = AFTER_LISA.0;
            w.harry.position[2] = AFTER_LISA.1;
        }
    }
    lisa_follow_track(w, s);
}

/// Harry, Lisa and the camera on their tracks, and the hum, while the timeline runs.
fn lisa_follow_track(w: &mut World, s: &mut Services<'_>) {
    let time = st(w).cutscene_time;
    if time < 0 {
        return;
    }
    if let Some(track) = st(w).track.clone() {
        if let Some((position, rotation)) = cutscene::character(&track, HERO, time) {
            w.harry.position = position;
            w.harry.rotation = rotation;
        }
        if step(w) < 18 {
            if let Some((position, rotation)) = cutscene::character(&track, LISA, time) {
                let c = crate::maps::first_character(w);
                c.position = position;
                c.rotation = rotation;
            }
        }
        let (at, along) = (cutscene::camera_at(&track, time), crate::camera::Along::track(&track, time));
        w.camera.set_projection(at.projection as i16);
        w.camera.move_along(at.position, None, along);
        w.camera.look_along(at.look_at, None, along);
    }
    let dt = w.clock.delta_time;
    if step(w) == 1 || step(w) == 2 {
        let hum = st(w).hum.wrapping_add((dt >> 1) as i16).min(q12(0.25) as i16);
        st(w).hum = hum;
    }
    if step(w) >= 10 {
        let rate = (w.random.next_15_bits() as u32 % q12(0.5) as u32) as i32 + q12(0.5);
        let hum = (st(w).hum as i32).wrapping_add(maths::mul_fixed(rate, dt) >> 3).min(q12(1.0));
        st(w).hum = hum as i16;
    }
    let pitch = wavering_pitch(w);
    let loudness = st(w).hum as i32 >> 5;
    requests::update_with_falloff(w, s, HUM_SOUND, HUM_PLACE, loudness, q12(32.0), pitch);
}

// ---- The elevator's scene -------------------------------------------------------------------------------------------

/// A door pair's speed raised by `rate` a second up to `top`.
fn speed_up_doors(w: &mut World, pair: usize, rate: i32, top: i32) {
    let dt = w.clock.delta_time;
    let state = st(w);
    state.door_speed[pair] = ((state.door_speed[pair] as i32).wrapping_add(maths::mul_fixed(dt, rate))).min(top) as i16;
}

/// How far door half `half` moves this frame at its pair's speed.
fn door_step(w: &mut World, half: usize) -> i32 {
    let dt = w.clock.delta_time;
    maths::mul_fixed(dt, st(w).door_speed[half >> 1] as i32)
}

/// Door halves 0 to `halves` opening: the odd ones to -145.45, the even ones to -129.45.
fn open_doors(w: &mut World, halves: usize) {
    for j in 0..halves {
        let moved = door_step(w, j);
        let z = &mut st(w).door_z[j];
        if j & 1 != 0 {
            *z = z.wrapping_sub(moved);
            if *z < q12(-145.45) {
                *z = q12(-145.45);
            }
        } else {
            *z = z.wrapping_add(moved);
            if *z > q12(-129.45) {
                *z = q12(-129.45);
            }
        }
    }
}

/// The four door halves closing (the odd ones back up, the even ones back down; the second pair's speed is 0).
fn close_doors(w: &mut World) {
    for j in 0..4 {
        let moved = door_step(w, j);
        let z = &mut st(w).door_z[j];
        *z = if j & 1 != 0 { z.wrapping_add(moved) } else { z.wrapping_sub(moved) };
    }
}

/// The trail asked for this step: from step 7 the four rectangles (the game's add and subtract ones) in the screen's
/// shade, which is the brightness, by how far a fade has come: the floor. The last frame's picture is always laid.
fn ask_trail(w: &mut World) {
    let floor = if step(w) >= 7 {
        let shade = (w.options.brightness as i32) * 8 + 4;
        maths::mul_fixed(shade, fade::fade_in_progress(w)) as u8
    } else {
        0
    };
    crate::effects::draw_trail(w, floor);
}

/// The camera tweened over 6 seconds, as the doors open.
fn camera_down(w: &mut World) {
    let x = events::tween_linear(w, q12(-0.37) - 1, q12(6.0), 0) + q12(58.21);
    let y = events::tween_linear(w, q12(4.34) + 1, q12(6.0), 1) - q12(7.23);
    let z = events::tween_linear(w, q12(3.08) + 1, q12(6.0), 2) - q12(144.62);
    move_camera(w, None, x, y, z, 0, 0, 0, 0, false);
    let x = events::tween_linear(w, q12(-2.25), q12(6.0), 3) + q12(56.92);
    let y = events::tween_linear(w, q12(2.96) + 1, q12(6.0), 4) - q12(4.5);
    let z = events::tween_linear(w, q12(2.5), q12(6.0), 5) - q12(141.99);
    look_camera(w, None, x, y, z, 0, 0, 0, 0, false);
}

/// The elevator's scene, the picture trailing throughout: Harry frozen and put before the doors, the camera above them
/// and the flashlight on; the fade awaited; the camera down over 6 seconds while the first pair of doors opens (from
/// 1.2 s), the second too (after 0.9 s more), and after 2.5 s line 42 ("I'm being summoned..."); then Harry put at the
/// doors, walking in slowed to a quarter with his line 43, the camera looking 1.6 m before him; the first pair closing
/// ever faster, the fade with line 46. At the end Harry free, the camera back, flag 472, the hum silenced. From step 3
/// the hum dies away. The skip button jumps to its fade from steps 3 to 11.
pub fn elevator_scene(w: &mut World, s: &mut Services<'_>) {
    ask_trail(w);
    if step(w) >= 3 && step(w) < 12 && skip_pressed(w) {
        crate::set_play_step(w, 12);
    }
    let now = step(w);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                fade_step(w, FADE_START, true, FADE_SCREEN_BORDERS, 0);
                st(w).voice_line = 0;
                st(w).door_speed = [0, 0];
                for timer in 0..6 {
                    events::reset_tween(w, timer);
                }
                move_camera(w, None, q12(58.21), q12(-7.23), q12(-144.62), 0, 0, 0, 0, true);
                look_camera(w, None, q12(56.92), q12(-4.5), q12(-141.99), 0, 0, 0, 0, true);
                w.harry.position[0] = q12(57.45);
                w.harry.position[2] = q12(-139.05);
                w.harry.rotation[1] = q12(-0.25) as i16;
                w.environment.flashlight_on(&mut w.save.item_toggles);
                set_story_flag(w, FLAG_475);
                next(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => fade_step(w, FADE_WAIT, true, FADE_SCREEN_BORDERS, 0),
        3..=6 => {
            if now == 6 {
                say(w, s, 42, &ELEVATOR_VOICES);
            }
            if now >= 5 {
                if step(w) == 5 {
                    events::wait(w, q12(2.5), false);
                }
                speed_up_doors(w, 1, q12(0.32), q12(0.14));
            }
            if now >= 4 {
                let halves = if step(w) == 4 {
                    events::wait(w, q12(0.9), false);
                    2
                } else {
                    4
                };
                speed_up_doors(w, 0, q12(0.32), q12(0.14));
                open_doors(w, halves);
            }
            if step(w) == 3 {
                events::wait(w, q12(1.2), false);
            }
            camera_down(w);
        }
        7 | 8 => {
            if now == 7 {
                w.harry.position[0] = q12(57.0);
                w.harry.position[2] = q12(-139.05);
                let z = w.harry.position[2];
                move_camera(w, None, q12(58.5), q12(-2.9), z, 0, 0, 0, 0, true);
                let x = w.harry.position[0] - q12(1.6);
                look_camera(w, None, x, q12(-0.3), z, 0, 0, 0, 0, true);
                crate::maps::set_waypoint(w, true, false, 0, deg(-90.0), q12(51.8), q12(-139.05));
                w.harry.rotation[1] = q12(-0.25) as i16;
                st(w).door_speed = [0, 0];
                next(w);
            }
            events::walk_harry(w, 53, 1, false);
            say(w, s, 43, &ELEVATOR_VOICES);
            look_camera(w, Some(w.harry.position), q12(-1.6), q12(-0.3), 0, 0, 0, 0, 0, false);
            w.clock.delta_time >>= 2;
            events::wait(w, q12(6.0), false);
        }
        9 => {
            events::walk_harry(w, 53, 1, false);
            say(w, s, 43, &ELEVATOR_VOICES);
            look_camera(w, Some(w.harry.position), q12(-1.6), q12(-0.3), 0, 0, 0, 0, 0, false);
            w.clock.delta_time >>= 2;
            speed_up_doors(w, 0, q12(0.55), q12(0.3));
            close_doors(w);
        }
        10 => {
            events::walk_harry(w, 53, 1, false);
            look_camera(w, Some(w.harry.position), q12(-1.6), q12(-0.3), 0, 0, 0, 0, 0, false);
            w.clock.delta_time >>= 2;
            speed_up_doors(w, 0, q12(0.55), q12(0.3));
            close_doors(w);
            events::wait(w, q12(3.0), false);
        }
        11 => {
            events::walk_harry(w, 53, 1, false);
            fade_step(w, FADE_AUTO, true, FADE_BLACK, q12(0.6));
            say(w, s, 46, &ELEVATOR_VOICES);
            w.clock.delta_time >>= 2;
            speed_up_doors(w, 0, 0x428, 0x1EB);
            close_doors(w);
        }
        12 => fade_step(w, FADE_AUTO, true, FADE_BLACK, 0),
        _ => {
            harry::unfreeze(w, s, 0);
            crate::set_play_state(w, PlayState::Gameplay);
            back_to_auto(w, true);
            set_story_flag(w, ELEVATOR_SCENE_OVER);
            fade_step(w, FADE_START, false, FADE_SCREEN_BORDERS, 0);
            st(w).hum = 0;
        }
    }
    if step(w) >= 3 {
        let dt = w.clock.delta_time;
        let hum = st(w).hum.wrapping_sub((dt >> 3) as i16).max(0);
        st(w).hum = hum;
    }
}

// ---- The map's objects ----------------------------------------------------------------------------------------------

/// The doors' models named and every half closed (z -137.45); the save point placed; once Lisa's scene is over the hum
/// started at full loudness; flag 219 cleared; the botany book readable once the chalkboard and the chalice were
/// looked at.
pub fn init_world_objects(w: &mut World, s: &mut Services<'_>) {
    let door_models = DOOR_NAMES.map(|name| map::set_model_name(w, name));
    let save_point = map::set_model_name(w, SAVE_POINT);
    let state = st(w);
    state.door_models = door_models;
    state.save_point = save_point;
    state.door_z = [q12(-137.45); 4];
    if flag(w, LISA_SCENE_OVER) {
        requests::request(w, s, HUM_SOUND);
        st(w).hum = q12(1.0) as i16;
    }
    clear_story_flag(w, FLAG_219);
    if flag(w, SEEN_CHALKBOARD) && flag(w, INSPECTED_CHALICE) {
        set_story_flag(w, BOTANY_BOOK_READABLE);
    }
}

/// The hum's loudness for `update_playing`: 255 less the hum's (in 16ths), at least 32.
fn hum_loudness(hum: i16) -> u8 {
    let level = hum as i32 >> 4;
    (if 0xFF - level >= 0x20 { !level } else { 0x20 }) as u8
}

/// Each frame: in the elevator's chunk the six door halves drawn at x 60.8 (each pair at its two halves' z) and the
/// hum wavering at its loudness; in the save room's chunk the save point drawn, and the hum wavering once Lisa's scene
/// is over.
pub fn update_world_objects(w: &mut World, s: &mut Services<'_>) {
    let [x, _, z] = w.harry.position;
    if harry_in_chunk(x, 2) && harry_in_chunk(z, -4) {
        for i in 0..6usize {
            let half = if i >= 2 { i - 2 } else { i };
            let state = st(w);
            let (z, model) = (state.door_z[half], state.door_models[i]);
            map::add_object(w, model, [q12(60.8), 0, z], [0; 3]);
        }
        let pitch = wavering_pitch(w);
        let loudness = hum_loudness(st(w).hum);
        requests::update_playing(w, s, HUM_SOUND as u16, 0, loudness, pitch);
    }
    if objects::in_chunk(x, 0, 0, -1, 1) && harry_in_chunk(z, -4) {
        let save_point = st(w).save_point;
        map::add_object(w, save_point, SAVE_POINT_AT, SAVE_POINT_TURN);
        if flag(w, LISA_SCENE_OVER) {
            let pitch = wavering_pitch(w);
            let loudness = hum_loudness(st(w).hum);
            requests::update_playing(w, s, HUM_SOUND as u16, 0, loudness, pitch);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The elevator's halves at their limits: opening stops at the game's -145.45 and -129.45.
    #[test]
    fn doors_open_to_their_limits() {
        let mut w = World::default();
        w.clock.delta_time = 2 * 4096;
        st(&mut w).door_z = [q12(-137.45); 4];
        st(&mut w).door_speed = [i16::MAX, 0];
        open_doors(&mut w, 2);
        assert_eq!(st(&mut w).door_z[0], q12(-129.45));
        assert_eq!(st(&mut w).door_z[1], q12(-145.45));
    }

    /// The hum's loudness, its floor at 32.
    #[test]
    fn hum_has_a_floor() {
        assert_eq!(hum_loudness(0), 255);
        assert_eq!(hum_loudness(q12(1.0) as i16), 32);
    }
}
