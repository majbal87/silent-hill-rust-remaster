// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The endings and the game cleared (map7_s03): the place's event functions 3 to 8 (its table on the disc), the ending
//! chosen, the scenes after the last fight, the staff roll's turn and the save marked cleared. The story after the fight
//! is the place's event table: flags 578 onward run these one by one (docs/notes/endings.md). The room's own values, its
//! objects and the cutscenes' tracks are here for both halves; the scene before the fight is `before_fight`.
//!
//! The ending is decided once, as the room's world objects are set up: Cybil saved (flag 449) gives 1, else 2; no vial (flag
//! 391 clear) adds 2. Good+ (1), good (2), bad+ (3), bad (4). Each scene runs on the timeline of a cutscene file, with the
//! characters' and camera's tracks each frame.
//!
//! Facts: Version 1's and Version 2's maps/map7_s03.rs (their maths, branches, order and values), the place's file (its
//! event table, its functions' indexes, the effect events each step spawns).
//!
//! Who decided what: the steps, flags, animations, times, sounds and the order, the game's. The console's, removed (GUARD.md
//! question 3): the file buffers the tracks were read into (all the endings' tracks are read once as the room is set up,
//! `read_tracks`); the model's memory slots (a kind is loaded with the file table's animation file or the ending's). A
//! step that waits for loads holds the step instead of holding the tick (a frame at most; nothing moves by it).

use engine::Services;
use engine::loads::LoadId;

use crate::anim::cutscene;
use crate::chars;
use crate::effects::ending::{self, CYBIL_ESCAPE_EVENTS, CYBIL_PART_EVENTS, ESCAPE_EVENTS, GOODBYE_EVENTS, GOOD_ENDING_EVENTS};
use crate::environment;
use crate::events::{self, AnimCommand, BORDERS_SHOWN, FADE_AUTO, FADE_BLACK, FADE_SCREEN_BORDERS, FADE_START, FADE_WHITE, Walker, set_story_flag, story_flag};
use crate::maps::places::map7_s03::beams;
use crate::maths::{self, Vector};
use crate::play::SESSION_CUTSCENE;
use crate::records::anims::Cutscene;
use crate::screens::credits;
use crate::sound::requests;
use crate::{PlayState, World, harry, input, items, map};

const fn q12(x: f32) -> i32 {
    (x * 4096.0) as i32
}

// ---- Story flags ----------------------------------------------------------------------------------------------------

const VIAL_FOUND: i32 = 391;
const CYBIL_SAVED: i32 = 449;
const FLAG_575: i32 = 575;
const AFTER_FIGHT_OVER: i32 = 579;
const FLAG_583: i32 = 583;
const FLAG_584: i32 = 584;
const FLAG_585: i32 = 585;
const FLAG_586: i32 = 586;
const STAFF_ROLL_DUE: i32 = 587;
const STAFF_ROLL_OVER: i32 = 588;
const FLAG_590: i32 = 590;
const FLAG_592: i32 = 592;
const FLAG_593: i32 = 593;

// ---- The characters, tracks and sounds --------------------------------------------------------------------------------

/// Characters: the Incubus, the ending's Cybil and Kaufmann, the Incubator and its bloody form.
pub(super) const INCUBUS: i32 = 22;
pub(super) const ENDING_CYBIL: i32 = 27;
pub(super) const INCUBATOR: i32 = 36;
pub(super) const BLOODY_INCUBATOR: i32 = 37;
pub(super) const ENDING_KAUFMANN: i32 = 39;
/// The animation files of the ending's forms (the game's table of files, the ending's swap).
const ENDING_ANIMS: [(i32, i32); 4] = [(ENDING_CYBIL, 156), (BLOODY_INCUBATOR, 21), (ENDING_KAUFMANN, 129), (INCUBATOR, 141)];

/// The cutscene's character places (the little Incubus shares Cybil's, Alessa the boss's).
pub(super) const CYBIL: usize = 0;
pub(super) const DAHLIA: usize = 1;
pub(super) const BOSS: usize = 2;
pub(super) const KAUFMANN: usize = 3;
pub(super) const BOSS_INCUBATOR: usize = 4;
pub(super) const BLOODY: usize = 5;

/// The tracks' names (the character tracks and the baby's).
const HERO: &[u8] = b"HERO";
const SIBYL: &[u8] = b"SIBYL";
const DARIA: &[u8] = b"DARIA";
const ARSIA: &[u8] = b"ARSIA";
const LITL: &[u8] = b"LITL";
const BIN_TRACK: &[u8] = b"BIN";
const KAU: &[u8] = b"KAU";
const MAR: &[u8] = b"MAR";
const BAR: &[u8] = b"BAR";
const BOS: &[u8] = b"BOS";
const BABY_TRACK: &[u8] = b"BABY";
const LIGHT: &[u8] = b"LIGHT";
const L_INT: &[u8] = b"L_INT";

/// The files of the cutscenes' tracks (records `cutscenes/<name>`).
pub(super) const LAST12: &str = "LAST12";
pub(super) const LAST3: &str = "LAST3";
pub(super) const LAST4: &str = "LAST4";
pub(super) const LAST5: &str = "LAST5";
const ENDAA: &str = "ENDAA";
const ENDAB: &str = "ENDAB";
const ENDBA: &str = "ENDBA";
const ENDBB: &str = "ENDBB";
const ENDC: &str = "ENDC";
const TRACKS: [&str; 9] = [LAST12, LAST3, LAST4, LAST5, ENDAA, ENDAB, ENDBA, ENDBB, ENDC];

/// Sounds: the voice stopped; the endings' sounds; the escape's rumbles; voice lines.
pub(super) const STOP_VOICE: i32 = 19;
const ENDING_SOUNDS: [i32; 3] = [1688, 1689, 1690];
const RUMBLE_SOUNDS: [i32; 2] = [1694, 1695];
const GOOD_ENDING_LINE: i32 = 4692;
const CYBIL_PART_LINE: i32 = 4753;
const GOODBYE_LINE: i32 = 4698;
const CYBIL_ESCAPE_LINE: i32 = 4708;
/// Sounds played in the middle at any distance, at full loudness.
const EVERYWHERE: i32 = requests::IN_THE_MIDDLE | requests::ANY_DISTANCE;
const FULL_LOUDNESS: i32 = 255;
/// The baby Harry is handed.
const BABY_ITEM: i32 = 168;
/// Harry's hidden held item while his hand is empty; song 35, the save screen's song.
const SONG_35: i32 = 35;
const CLEARED_MUSIC: i32 = 5;
/// The save's next-fear place; the ending's bit for the UFO's.
const NEXT_FEAR: i8 = 24;
/// The fade held faded out.
const FADED_OUT: i32 = 5;
/// The voice commands of the goodbye's lines, of Cybil's part.
const GOODBYE_VOICES: [u16; 9] = [4808, 4803, 4790, 4810, 4779, 4798, 4789, 4755, 4797];
const CYBIL_VOICES: [u16; 2] = [4814, 4815];

/// The models named in the room's objects, the scrolling scenery.
const REAL_HIDE: &str = "REAL_HID";
const URA_HIDE: &str = "URA_HIDE";
const UNDER_HIDE: &str = "UNDER_HI";
const BABY_HIDE: &str = "BABY_HID";
/// The bin and the nurse's model of the scene before the fight.
const BIN_HIDE: &str = "BIN_HIDE";
const NU_HIDE: &str = "NU_HIDE";
/// The scene's models in `Scene::models`: the three sceneries, the baby, the bin, the nurse's model.
const BABY_MODEL: usize = 3;
const BIN_MODEL: usize = 4;
const NU_MODEL: usize = 5;
/// The room's light: hanging on nothing at (139.7, -4.5, -98.1), pointing down, at double strength.
const LIGHT_PLACE: Vector = [q12(139.7), q12(-4.5), q12(-98.1)];
const LIGHT_DOWN: i16 = -1024;
/// The nurse's model's place and its quarter turn.
const NU_PLACE: Vector = [q12(139.7), 0, q12(-99.1)];
const NU_TURN: i16 = -1024;
/// The bin's full turn: 3.6 seconds.
const BIN_TURN_TIME: i32 = q12(3.6);
/// Scenery scrolling past: where it starts, how far it goes before it comes round.
const SCROLL_PLACE: Vector = [q12(100.0), 0, q12(-140.0)];
const SCROLL_LENGTH: i32 = q12(20.0);

/// The trigger bits of the two sceneries.
const ALL_TRIGGERS: i32 = 0xFFFF;
const REAL_TRIGGERS: u16 = 2;
const OTHER_TRIGGERS: u16 = 4;

/// The scenes' own values from frame to frame (held with the effect they drive, `w.effects.ending.scene`).
#[derive(Clone, Debug, Default)]
pub struct Scene {
    /// The ending: 1 good+, 2 good, 3 bad+, 4 bad.
    pub ending: i32,
    /// The running scene's step, 0 while starting (the game's own byte).
    pub(super) scene_step: u8,
    /// The track shown and the time on it (-1 none, as the game has it).
    pub(super) track: &'static str,
    pub(super) time: i32,
    /// The tracks read as the room is set up.
    reads: Vec<(&'static str, LoadId)>,
    tracks: Vec<(&'static str, Cutscene)>,
    /// Who follows a track.
    pub(super) move_hero: bool,
    pub(super) move_sibyl: bool,
    pub(super) move_daria: bool,
    pub(super) move_arsia: bool,
    pub(super) move_kau: bool,
    pub(super) move_mar: bool,
    pub(super) move_bar: bool,
    pub(super) move_litl: bool,
    pub(super) move_bos: bool,
    pub(super) move_bin: bool,
    pub(super) move_baby: bool,
    /// The nurse's model shown.
    pub(super) show_nu: bool,
    /// The bin: its turn, its place and angles along its track.
    pub(super) bin_turn: i16,
    pub(super) bin_place: Vector,
    bin_angles: [i16; 3],
    /// The scene before the fight's own values.
    pub(super) before: super::before_fight::State,
    /// The scrolling scenery shown (the other world's 2 holds the scroll).
    pub(super) real: u8,
    pub(super) other: u8,
    pub(super) under: u8,
    scrolled: i32,
    /// The scroll's wraps counted, for the copies' ids in the drawing only (ours: the game never reads it).
    scenery_wraps: u8,
    /// The change to preset 17, 0 to 100 (q12).
    preset_blend: i32,
    /// The spoken line's progress.
    pub(super) voice_line: u8,
    /// The last step each effect-event table ran in.
    last_good: i32,
    last_goodbye: i32,
    last_escape: i32,
    last_cybil: i32,
    last_cybil_escape: i32,
    /// The models of the scrolling scenery, the baby, the bin and the nurse's model.
    models: [usize; 6],
    baby_angles: [i16; 3],
    baby_place: Vector,
}

pub(super) fn sc(w: &mut World) -> &mut Scene {
    &mut w.effects.ending.scene
}

pub(super) fn flag(w: &World, f: i32) -> bool {
    story_flag(w, f)
}

pub(super) fn step(w: &World) -> i32 {
    w.states.play_steps[0]
}

pub(super) fn next(w: &mut World) {
    crate::next_play_step(w);
}

pub(super) fn animate(w: &mut World, who: Walker, state: i32) {
    events::animate(w, AnimCommand::SetState, who, state, false);
}

pub(super) fn fade(w: &mut World, command: u32, out: bool, kind: i32) {
    events::screen_fade(w, command, out, kind, 0, false);
}

fn fade_at(w: &mut World, command: u32, out: bool, kind: i32, speed: i32) {
    events::screen_fade(w, command, out, kind, speed, false);
}

/// The timeline moved on at `rate` keyframes a second from `start` to `end` (whole keyframes).
pub(super) fn advance(w: &mut World, rate: f32, start: i32, end: i32, clamp: bool, then_next: bool) {
    let time = sc(w).time;
    let time = events::advance_cutscene_timer(w, time, q12(rate), q12(start as f32), q12(end as f32), clamp, then_next);
    sc(w).time = time;
}

pub(super) fn say(w: &mut World, s: &mut Services<'_>, message: i32, voices: &[u16]) {
    let line = sc(w).voice_line;
    let after = events::show_spoken_message(w, s, message, voices, line);
    sc(w).voice_line = after;
}

/// Sets `who` visible or not.
pub(super) fn set_visible(w: &mut World, who: usize, on: bool) {
    if let Some(c) = w.chars.list.get_mut(who) {
        c.anim.visible = on;
    }
}

/// Ending character `kind`'s model asked for in slot `slot` (4 and 5: the ending's animation files).
pub(super) fn load_ending_character(w: &mut World, s: &mut Services<'_>, kind: i32, slot: i32) {
    let anim = if slot >= 4 { ENDING_ANIMS.iter().find(|a| a.0 == kind).map(|a| a.1) } else { None };
    chars::load_model_with_animation(w, s, kind, anim);
}

/// The asked models set up; false while the files are not in (the step waits, moving nothing).
pub(super) fn finish_loads(w: &mut World, s: &mut Services<'_>) -> bool {
    chars::finish_loads(w, s);
    w.files.length() == 0
}

/// Place `who` cleared to a new character of kind `kind`, shown (a new character: its own id, so that it is drawn and
/// aimed at as itself).
pub(super) fn clear_character(w: &mut World, who: usize, kind: i32) {
    chars::reserve_place(w, who);
    let id = chars::new_id(&mut w.chars);
    let c = &mut w.chars.list[who];
    *c = chars::Character { id, used: true, kind, ..Default::default() };
    c.anim.visible = true;
}

/// Place `who` no character.
pub(super) fn remove_character(w: &mut World, who: usize) {
    if let Some(c) = w.chars.list.get_mut(who) {
        c.kind = 0;
    }
}

/// Character `who` fading by `rate` a second, up to 1.
fn fade_more(w: &mut World, who: usize, rate: i32) {
    let dt = maths::mul_fixed(w.clock.delta_time, rate);
    if let Some(c) = w.chars.list.get_mut(who) {
        c.fade = c.fade.wrapping_add(dt as i16).min(q12(1.0) as i16);
    }
}

/// The boss's control state set to die in the scene, as the Incubus's `die_in_scene` queues it.
fn die_in_scene(w: &mut World, who: usize) {
    if let Some(c) = w.chars.list.get_mut(who) {
        if c.control_state != 0 {
            c.control_state = 3;
            c.state_step = 0;
        } else {
            c.state_step = 3;
        }
    }
}

/// The ending's preset change moved on by `rate` a second, at most 100.
fn raise_preset(w: &mut World, rate: i32, cap: bool) {
    let dt = w.clock.delta_time;
    sc(w).preset_blend += maths::mul_fixed(dt, rate);
    if cap && sc(w).preset_blend > q12(100.0) {
        sc(w).preset_blend = q12(100.0);
    }
    let v = sc(w).preset_blend;
    w.environment.blend_step(v);
}

/// The change to preset 17, starting from where the blend is.
fn change_to_preset(w: &mut World) {
    w.environment.change_presets(&w.data.tables3d.light, 17, 17, Some(environment::Transition { from: 0, to: q12(100.0) }));
}

/// Sound `sound` at full loudness everywhere.
fn play_everywhere(w: &mut World, s: &mut Services<'_>, sound: i32) {
    requests::play_at(w, s, sound, [0; 3], FULL_LOUDNESS, EVERYWHERE);
}

fn stop_all_ending_sounds(w: &mut World, s: &mut Services<'_>) {
    for sound in ENDING_SOUNDS {
        requests::stop(w, s, sound);
    }
}

/// Harry frozen and a cutscene's borders: the step 0 of the scene starting.
fn cutscene_start(w: &mut World, s: &mut Services<'_>) {
    harry::freeze(w, s);
    w.events.borders.step = BORDERS_SHOWN;
    w.states.play_steps[0] = 0;
    w.play.session_flags |= SESSION_CUTSCENE;
    items::held::show(w, false);
    harry::empty_hand(w);
    crate::effects::blood::clear(w);
}

// ---- The events ---------------------------------------------------------------------------------------------------

/// The place's event function `index` (2: the scene before the fight); false when the place has none there.
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) -> bool {
    match index {
        2 => super::before_fight::before_last_fight(w, s),
        3 => after_last_fight(w, s),
        4 => ending_scene(w, s),
        5 => cheryl_goodbye(w, s),
        6 => cybil_after_goodbye(w, s),
        7 => staff_roll(w, s),
        8 => game_cleared(w, s),
        _ => return false,
    }
    true
}

/// The boss beaten: Harry frozen and his weapon put away; the good ending's scene; then flag 579.
fn after_last_fight(w: &mut World, s: &mut Services<'_>) {
    let scene = sc(w).scene_step;
    match scene {
        0 | 1 => {
            if scene == 0 {
                cutscene_start(w, s);
                sc(w).scene_step = 1;
            }
            good_ending_scene(w, s);
        }
        _ => {
            crate::set_play_state(w, PlayState::Gameplay);
            sc(w).scene_step = 0;
            set_story_flag(w, AFTER_FIGHT_OVER);
        }
    }
    cutscene_tracks(w, s);
}

/// The ending's cutscene: the escape with Cybil or without her, Harry's health held full, the staff roll due.
fn ending_scene(w: &mut World, s: &mut Services<'_>) {
    if sc(w).scene_step == 0 {
        if flag(w, CYBIL_SAVED) {
            escape_with_cybil(w, s);
            set_story_flag(w, FLAG_583);
        } else {
            escape_scene(w, s);
            set_story_flag(w, FLAG_585);
        }
        set_story_flag(w, STAFF_ROLL_DUE);
        w.harry.health = q12(100.0);
    } else {
        crate::set_play_state(w, PlayState::Gameplay);
        sc(w).scene_step = 0;
    }
    let vblanks = w.clock.frames;
    w.credits.roll_time = w.credits.roll_time.wrapping_add(vblanks as i32);
    cutscene_tracks(w, s);
}

/// Cheryl's goodbye; after it Cybil's part next (flag 584), or the sounds stopped and the effect off (flag 586).
fn cheryl_goodbye(w: &mut World, s: &mut Services<'_>) {
    let scene = sc(w).scene_step;
    match scene {
        0 | 1 => {
            if scene == 0 {
                cutscene_start(w, s);
                w.harry.health = q12(100.0);
                sc(w).scene_step = 1;
            }
            goodbye_scene(w, s);
        }
        _ => {
            let finish = if scene == 2 {
                sc(w).scene_step = 3;
                if flag(w, CYBIL_SAVED) {
                    set_story_flag(w, FLAG_584);
                    false
                } else {
                    set_story_flag(w, FLAG_586);
                    stop_all_ending_sounds(w, s);
                    w.effects.ending.on = false;
                    true
                }
            } else {
                true
            };
            if finish {
                crate::set_play_state(w, PlayState::Gameplay);
                sc(w).scene_step = 0;
                set_story_flag(w, STAFF_ROLL_DUE);
            }
        }
    }
    cutscene_tracks(w, s);
}

/// Cybil's part after the goodbye.
fn cybil_after_goodbye(w: &mut World, s: &mut Services<'_>) {
    match sc(w).scene_step {
        0 | 1 => {
            if sc(w).scene_step == 0 {
                w.events.borders.step = BORDERS_SHOWN;
                w.states.play_steps[0] = 0;
                sc(w).scene_step = 1;
                w.play.session_flags |= SESSION_CUTSCENE;
            }
            cybil_scene(w, s);
        }
        _ => {
            crate::set_play_state(w, PlayState::Gameplay);
            set_story_flag(w, FLAG_590);
        }
    }
    cutscene_tracks(w, s);
}

/// The good ending, the Incubus beaten: along LAST4's timeline.
fn good_ending_scene(w: &mut World, s: &mut Services<'_>) {
    if step(w) >= 12 {
        crate::input::feel::because(w, crate::input::feel::Cause::Ending); // the controller feel's note
        input::rumble_heavy(w);
    }
    let st = step(w);
    match st {
        0 | 1 => {
            if st == 0 {
                sc(w).track = LAST4;
                sc(w).time = 0;
                sc(w).voice_line = 0;
                animate(w, Walker::Harry, 182);
                // Version 1 asks the ending's slot here, reading the ending's file 21 (BAR_LAST): that file is the
                // first 296 keyframes of the kind's own file 20 (BAR), whole and unchanged, and every animation of these
                // scenes lies in them (keyframes 0-295), so the kind is kept as loaded (nothing built in the scene).
                load_ending_character(w, s, BLOODY_INCUBATOR, 2);
                w.effects.ending.on = false;
                w.random.seed = 0;
                w.environment.attachment.strength = q12(1.0) as i16;
                next(w);
            }
            advance(w, 10.0, 0, 24, true, true);
        }
        2 => {
            if !finish_loads(w, s) {
                return;
            }
            requests::seek_voice_line(w, GOOD_ENDING_LINE);
            events::wait(w, q12(0.3), false);
        }
        3 | 4 => {
            if st == 3 {
                requests::request(w, s, GOOD_ENDING_LINE);
                die_in_scene(w, BOSS);
                next(w);
            }
            advance(w, 10.0, 25, 175, true, true);
        }
        5 | 6 => {
            if st == 5 {
                animate(w, Walker::Harry, 183);
                chars::set_see_through(w, INCUBUS, true);
                beams::set_scene(w, 11);
                next(w);
            }
            advance(w, 10.0, 176, 200, false, true);
        }
        7 | 8 => {
            if st == 7 {
                clear_character(w, BLOODY, BLOODY_INCUBATOR);
                set_visible(w, BLOODY, false);
                beams::set_scene(w, 12);
                next(w);
            }
            advance(w, 10.0, 176, 253, true, true);
            fade_more(w, BOSS, q12(0.15));
        }
        9 | 10 => {
            if st == 9 {
                sc(w).move_bar = true;
                set_visible(w, BLOODY, true);
                animate(w, Walker::Character(BLOODY), 6);
                chars::set_see_through(w, BLOODY_INCUBATOR, true);
                set_fade(w, BLOODY, q12(0.751) as i16);
                remove_character(w, BOSS);
                beams::set_scene(w, 13);
                sc(w).move_bos = false;
                let at = w.chars.list.get(BOSS).map_or([0; 3], |c| c.position);
                ending::start_sparks(w, at);
                ending::start_particles(w);
                set_story_flag(w, FLAG_592);
                next(w);
            }
            advance(w, 10.0, 254, 314, true, true);
            let dt = maths::mul_fixed(w.clock.delta_time, q12(0.25));
            if let Some(c) = w.chars.list.get_mut(BLOODY) {
                c.fade = c.fade.wrapping_sub(dt as i16).max(0);
            }
        }
        11 | 12 => {
            if st == 11 {
                animate(w, Walker::Harry, 174);
                animate(w, Walker::Character(BLOODY), 7);
                // Version 1 makes Alessa solid here; the owner (Nov 15, 10:03 pm) keeps her white dress see-through
                // at both of the original's solid moments, as she is everywhere else in this room.
                chars::set_see_through(w, BLOODY_INCUBATOR, true);
                next(w);
                w.effects.ending.on = true;
                w.effects.ending.stage = 0;
                set_story_flag(w, FLAG_593);
            }
            advance(w, 10.0, 315, 420, true, true);
        }
        13 | 14 => {
            if st == 13 {
                animate(w, Walker::Character(BLOODY), 2);
                items::held::hold(&mut w.items, BABY_ITEM);
                beams::set_scene(w, 14);
                next(w);
            }
            advance(w, 10.0, 421, 475, true, true);
        }
        15 => {
            advance(w, 10.0, 476, 536, true, false);
            next(w);
        }
        16 => advance(w, 10.0, 476, 536, true, true),
        17 | 18 => {
            if st == 17 {
                animate(w, Walker::Character(BLOODY), 3);
                sc(w).move_baby = true;
                play_everywhere(w, s, ENDING_SOUNDS[1]);
                beams::set_scene(w, 15);
                next(w);
            }
            advance(w, 10.0, 537, 600, true, true);
        }
        19 | 20 => {
            if st == 19 {
                if !finish_loads(w, s) {
                    return;
                }
                animate(w, Walker::Harry, 179);
                chars::set_see_through(w, BLOODY_INCUBATOR, true);
                // Her materials averaging from here on (Version 1's map7_s03.rs:2450, set_materials(BLOODY_INCUBATOR, 0)).
                chars::set_blend(w, BLOODY_INCUBATOR, 0);
                sc(w).move_baby = false;
                items::held::show(w, true);
                next(w);
            }
            advance(w, 10.0, 601, 619, false, true);
        }
        21 | 22 => {
            if st == 21 {
                animate(w, Walker::Character(BLOODY), 4);
                next(w);
            }
            advance(w, 10.0, 601, 635, true, true);
        }
        23 => {
            advance(w, 10.0, 636, 653, true, false);
            next(w);
        }
        24 => advance(w, 10.0, 636, 653, true, true),
        25 | 26 => {
            if st == 25 {
                animate(w, Walker::Harry, 180);
                next(w);
            }
            advance(w, 10.0, 654, 721, true, true);
        }
        27 | 28 => {
            if st == 27 {
                animate(w, Walker::Character(BLOODY), 8);
                let kind = if flag(w, CYBIL_SAVED) { ENDING_CYBIL } else { ENDING_KAUFMANN };
                load_ending_character(w, s, kind, 4);
                requests::stop(w, s, ENDING_SOUNDS[1]);
                play_everywhere(w, s, ENDING_SOUNDS[0]);
                next(w);
            }
            advance(w, 10.0, 722, 752, true, true);
        }
        29 | 30 => {
            if st == 29 {
                animate(w, Walker::Harry, 180);
                animate(w, Walker::Character(BLOODY), 9);
                w.harry.flex_y = 1;
                set_story_flag(w, FLAG_593);
                next(w);
            }
            advance(w, 10.0, 753, 843, true, true);
        }
        31 | 32 => {
            if st == 31 {
                animate(w, Walker::Harry, 181);
                next(w);
            }
            advance(w, 10.0, 844, 935, true, true);
        }
        33 => {
            if flag(w, CYBIL_SAVED) {
                if !finish_loads(w, s) {
                    return;
                }
                clear_character(w, CYBIL, ENDING_CYBIL);
                sc(w).move_sibyl = true;
                set_visible(w, CYBIL, false);
                next(w);
            } else {
                crate::set_play_step_at(w, 0, 38);
            }
        }
        34 | 35 => {
            if st == 34 {
                animate(w, Walker::Character(CYBIL), 26);
                set_visible(w, CYBIL, true);
                remove_character(w, BLOODY);
                load_ending_character(w, s, ENDING_KAUFMANN, 5);
                requests::seek_voice_line(w, CYBIL_PART_LINE);
                sc(w).move_bar = false;
                next(w);
            }
            advance(w, 10.0, 936, 975, true, true);
        }
        36 | 37 => {
            if st == 36 {
                animate(w, Walker::Character(CYBIL), 25);
                requests::request(w, s, CYBIL_PART_LINE);
                ending::clear_sparks(w);
                next(w);
            }
            advance(w, 10.0, 976, 1058, true, true);
            if step(w) != 37 {
                requests::control(w, s, STOP_VOICE);
            }
        }
        38 => {
            if !finish_loads(w, s) {
                return;
            }
            clear_character(w, KAUFMANN, ENDING_KAUFMANN);
            next(w);
        }
        39 | 40 => {
            if st == 39 {
                animate(w, Walker::Character(KAUFMANN), 21);
                sc(w).move_kau = true;
                next(w);
            }
            advance(w, 10.0, 1059, 1122, true, true);
        }
        41 => fade(w, FADE_AUTO, true, 0),
        _ => {
            crate::set_play_state(w, PlayState::Gameplay);
            remove_character(w, KAUFMANN);
            sc(w).move_kau = false;
            requests::stop(w, s, ENDING_SOUNDS[0]);
            sc(w).scene_step += 1;
        }
    }
    if w.effects.ending.on {
        match w.effects.ending.stage {
            0 => {
                if sc(w).time > q12(700.0) {
                    w.effects.ending.stage = 1;
                }
            }
            1 => {
                maybe_spark(w, s, 0x70);
                if step(w) >= 34 {
                    ending::set_spark_loudness(w, 32);
                    w.effects.ending.stage += 1;
                }
            }
            2 => maybe_spark(w, s, 0xF8),
            _ => {}
        }
        let st = step(w);
        w.effects.ending.flash = if (30..40).contains(&st) {
            if st < 33 { 1 } else { 2 }
        } else {
            0
        };
        // From step 33 the scene draws the flash's second place too, as well as the frame hook: twice a frame, added.
        w.effects.ending.flash_again = (33..40).contains(&st);
        run_events(w, GOOD_ENDING_EVENTS, |sc| &mut sc.last_good);
    }
}

fn set_fade(w: &mut World, who: usize, v: i16) {
    if let Some(c) = w.chars.list.get_mut(who) {
        c.fade = v;
    }
}

/// A spark of the ending's effect when the random number has none of `mask`'s bits.
fn maybe_spark(w: &mut World, s: &mut Services<'_>, mask: i32) {
    if w.random.next_15_bits() & mask == 0 {
        ending::spark_burst(w, s);
    }
}

fn run_events(w: &mut World, table: &[&[ending::EffectEvent]], last: impl Fn(&mut Scene) -> &mut i32) {
    let mut value = *last(sc(w));
    ending::run_step_events(w, table, &mut value);
    *last(sc(w)) = value;
}

/// The Incubator beaten (the bad endings), Cheryl's goodbye: LAST5's timeline from 69.
fn goodbye_scene(w: &mut World, s: &mut Services<'_>) {
    let st = step(w);
    if (6..10).contains(&st) {
        crate::input::feel::because(w, crate::input::feel::Cause::Ending); // the controller feel's note
        input::rumble_heavy(w);
    }
    match st {
        0 | 1 => {
            if st == 0 {
                sc(w).track = LAST5;
                chars::incubator::set_fight(w, false);
                animate(w, Walker::Harry, 51);
                animate(w, Walker::Character(BOSS_INCUBATOR), 3);
                sc(w).voice_line = 0;
                sc(w).time = q12(69.0);
                requests::request(w, s, GOODBYE_LINE);
                w.environment.attachment.strength = q12(0.8) as i16;
                beams::set_scene(w, 7);
                next(w);
            }
            advance(w, 6.8, 69, 143, true, false);
            events::animate(w, AnimCommand::AwaitEnd, Walker::Character(BOSS_INCUBATOR), 0, false);
        }
        2 => {
            advance(w, 6.8, 69, 143, true, true);
            if step(w) != 2 {
                requests::control(w, s, STOP_VOICE);
            }
        }
        3 => {
            sc(w).time = q12(144.0);
            say(w, s, 82, &GOODBYE_VOICES);
        }
        4 => say(w, s, 84, &GOODBYE_VOICES),
        5 | 6 => {
            if st == 5 {
                load_ending_character(w, s, ENDING_CYBIL, 5);
                let at = w.harry.position;
                ending::start_sparks(w, at);
                ending::start_particles(w);
                w.effects.ending.stage = 0;
                w.effects.ending.on = true;
                beams::set_scene(w, 8);
                next(w);
            }
            advance(w, 12.0, 145, 201, true, true);
            fade_more(w, BOSS_INCUBATOR, q12(0.25));
        }
        7 | 8 => {
            if st == 7 {
                animate(w, Walker::Harry, 162);
                w.environment.attachment.strength = q12(0.7) as i16;
                remove_character(w, BOSS_INCUBATOR);
                sc(w).move_mar = false;
                next(w);
            }
            say(w, s, 86, &GOODBYE_VOICES);
            advance(w, 6.5, 202, 301, true, false);
        }
        9 => {
            say(w, s, 87, &GOODBYE_VOICES);
            advance(w, 6.5, 202, 301, true, false);
        }
        10 => {
            say(w, s, 90, &GOODBYE_VOICES);
            advance(w, 6.5, 202, 301, true, false);
        }
        11 | 12 => {
            if st == 11 {
                next(w);
            }
            fade(w, FADE_AUTO, true, 0);
            advance(w, 6.5, 202, 301, true, false);
        }
        _ => {
            w.states.play_steps[0] = 0;
            sc(w).scene_step += 1;
            fade(w, FADE_START, false, FADE_SCREEN_BORDERS);
        }
    }
    if w.effects.ending.on {
        ending::update_sparks_alone(w);
        if w.effects.ending.on {
            run_events(w, GOODBYE_EVENTS, |sc| &mut sc.last_goodbye);
        }
    }
}

/// The good ending without Cybil, the escape.
fn escape_scene(w: &mut World, s: &mut Services<'_>) {
    if step(w) == 8 {
        crate::maps::particle_weather(w, 2, 127);
    }
    if step(w) >= 8 {
        let mode = if step(w) != 8 { 1 } else { 0 };
        crate::maps::run_particles(w, s, mode);
    }
    let st = step(w);
    if (1..6).contains(&st) {
        crate::input::feel::because(w, crate::input::feel::Cause::Ending); // the controller feel's note
        input::rumble_heavy(w);
    }
    match st {
        0 => requests::crossfade_to(w, s, SONG_35),
        1 | 2 => {
            if st == 1 {
                animate(w, Walker::Harry, 176);
                sc(w).track = ENDBA;
                sc(w).move_hero = true;
                sc(w).move_bar = false;
                sc(w).other = 1;
                sc(w).under = 1;
                fade(w, FADE_START, false, 0);
                let at = w.harry.position;
                ending::start_sparks(w, at);
                ending::start_particles(w);
                w.effects.ending.stage = 0;
                w.effects.ending.on = true;
                w.effects.ending.held = true;
                credits::load_roll(w, s);
                chars::set_see_through(w, BLOODY_INCUBATOR, true);
                next(w);
            }
            advance(w, 10.0, 0, 89, true, true);
        }
        3 => advance(w, 10.0, 90, 160, true, true),
        4 | 5 => {
            if st == 4 {
                // The roll's file (asked for in step 2) is in before the scene goes on, as Version 1 waits here.
                if !crate::files::wait_until_empty(w, s) {
                    return;
                }
                sc(w).track = ENDBB;
                sc(w).time = 0;
                sc(w).move_hero = false;
                sc(w).move_bar = true;
                sc(w).other = 0;
                sc(w).under = 0;
                animate(w, Walker::Harry, 51);
                animate(w, Walker::Character(BLOODY), 11);
                w.harry.position[0] = q12(140.0);
                w.harry.position[2] = q12(-100.0);
                w.harry.anim.visible = false;
                set_story_flag(w, FLAG_575);
                let ending = sc(w).ending;
                credits::prepare_roll(w, s, ending);
                w.effects.ending.held = false;
                next(w);
            }
            advance(w, 10.0, 0, 60, true, true);
        }
        6 => fade(w, FADE_AUTO, true, 0),
        7 => {
            if credits::start_song(w, s) {
                next(w);
            }
        }
        8 | 9 => {
            if st == 8 {
                sc(w).track = ENDBA;
                remove_character(w, BLOODY);
                sc(w).time = q12(161.0);
                animate(w, Walker::Harry, 176);
                sc(w).move_hero = true;
                sc(w).move_bar = false;
                w.effects.ending.on = false;
                sc(w).real = 1;
                w.harry.anim.visible = true;
                fade(w, FADE_START, false, 0);
                sc(w).preset_blend = q12(70.0);
                environment::set_presets(w, 9, 9);
                change_to_preset(w);
                next(w);
            }
            advance(w, 10.0, 161, 291, true, true);
            raise_preset(w, q12(10.0), true);
        }
        10 | 11 => {
            if st == 10 {
                fade(w, FADE_START, false, FADE_SCREEN_BORDERS);
                next(w);
            }
            fade_at(w, FADE_AUTO, true, FADE_WHITE, q12(1.0));
        }
        _ => {
            sc(w).scene_step += 1;
            stop_all_ending_sounds(w, s);
            sc(w).real = 0;
            w.states.play_steps[0] = 0;
            w.effects.ending.on = false;
            harry::unfreeze(w, s, 0);
            crate::set_play_state(w, PlayState::Gameplay);
        }
    }
    if w.effects.ending.on {
        if matches!(w.effects.ending.stage, 0 | 1) {
            maybe_spark(w, s, 0x70);
        }
        if w.effects.ending.on {
            run_events(w, ESCAPE_EVENTS, |sc| &mut sc.last_escape);
        }
    }
}

/// The good ending with Cybil, the escape.
fn escape_with_cybil(w: &mut World, s: &mut Services<'_>) {
    if step(w) == 31 {
        crate::maps::particle_weather(w, 2, 127);
    }
    if step(w) >= 31 {
        let mode = if step(w) != 31 { 1 } else { 0 };
        crate::maps::run_particles(w, s, mode);
    }
    let st = step(w);
    if (1..14).contains(&st) {
        crate::input::feel::because(w, crate::input::feel::Cause::Ending); // the controller feel's note
        input::rumble_heavy(w);
    }
    match st {
        0 => requests::crossfade_to(w, s, SONG_35),
        1 | 2 => {
            if st == 1 {
                if !finish_loads(w, s) {
                    return;
                }
                sc(w).track = ENDAA;
                sc(w).time = 0;
                animate(w, Walker::Harry, 176);
                animate(w, Walker::Character(CYBIL), 2);
                load_ending_character(w, s, BLOODY_INCUBATOR, 5);
                sc(w).other = 1;
                sc(w).under = 1;
                set_visible(w, BLOODY, false);
                let at = w.harry.position;
                ending::start_sparks(w, at);
                ending::start_particles(w);
                w.effects.ending.stage = 0;
                w.effects.ending.on = true;
                w.effects.ending.sparks_held = false;
                w.effects.ending.held = true;
                play_everywhere(w, s, ENDING_SOUNDS[0]);
                next(w);
            }
            fade(w, FADE_AUTO, false, 0);
            advance(w, 10.0, 0, 64, true, false);
        }
        3 => advance(w, 10.0, 0, 64, false, true),
        4 | 5 => {
            if st == 4 {
                play_everywhere(w, s, RUMBLE_SOUNDS[0]);
                play_everywhere(w, s, RUMBLE_SOUNDS[1]);
                next(w);
            }
            advance(w, 10.0, 0, 68, true, true);
        }
        6 | 7 => {
            if st == 6 {
                animate(w, Walker::Harry, 177);
                play_everywhere(w, s, RUMBLE_SOUNDS[0]);
                animate(w, Walker::Character(CYBIL), 27);
                requests::request(w, s, CYBIL_ESCAPE_LINE);
                sc(w).other = 2;
                next(w);
            }
            advance(w, 10.0, 69, 89, true, true);
        }
        8 | 9 => {
            if st == 8 {
                animate(w, Walker::Harry, 184);
                animate(w, Walker::Character(CYBIL), 29);
                next(w);
            }
            advance(w, 10.0, 90, 98, true, true);
        }
        10 | 11 => {
            if st == 10 {
                credits::load_roll(w, s);
                next(w);
            }
            fade_at(w, FADE_AUTO, true, FADE_WHITE, q12(0.5));
        }
        12..=15 => {
            if st == 12 {
                ending::hold_particles(w);
                ending::freeze_sparks(w);
                w.effects.ending.sparks_held = true;
                requests::stop(w, s, ENDING_SOUNDS[0]);
                play_everywhere(w, s, ENDING_SOUNDS[1]);
                next(w);
            }
            if st <= 13 {
                set_story_flag(w, FLAG_575);
                if !requests::idle(w) {
                    return;
                }
                if !finish_loads(w, s) {
                    return;
                }
                clear_character(w, BLOODY, BLOODY_INCUBATOR);
                set_visible(w, BLOODY, false);
                let ending = sc(w).ending;
                credits::prepare_roll(w, s, ending);
                next(w);
            }
            if st <= 14 {
                animate(w, Walker::Harry, 178);
                fade_at(w, FADE_START, false, FADE_WHITE, q12(0.5));
                next(w);
            }
            if credits::start_song(w, s) {
                next(w);
            }
        }
        16 => advance(w, 10.0, 99, 154, true, true),
        17 | 18 => {
            if st == 17 {
                sc(w).track = ENDAB;
                sc(w).time = 0;
                sc(w).move_bar = true;
                sc(w).move_sibyl = false;
                sc(w).move_hero = false;
                set_visible(w, BLOODY, true);
                animate(w, Walker::Harry, 51);
                animate(w, Walker::Character(CYBIL), 5);
                animate(w, Walker::Character(BLOODY), 9);
                chars::set_see_through(w, BLOODY_INCUBATOR, true);
                w.harry.position[0] = q12(140.0);
                w.harry.position[2] = q12(-100.0);
                sc(w).other = 0;
                sc(w).under = 0;
                w.effects.ending.held = false;
                w.effects.ending.stage = 0;
                w.harry.anim.visible = false;
                let at = w.harry.position;
                ending::start_sparks(w, at);
                next(w);
                w.random.seed = 0;
            }
            advance(w, 10.0, 0, 60, true, true);
        }
        19 => fade(w, FADE_AUTO, true, 0),
        20 | 21 => {
            if st == 20 {
                sc(w).track = ENDAA;
                sc(w).move_bar = false;
                sc(w).move_sibyl = true;
                sc(w).move_hero = true;
                sc(w).time = q12(155.0);
                animate(w, Walker::Harry, 176);
                animate(w, Walker::Character(CYBIL), 2);
                sc(w).other = 1;
                w.harry.anim.visible = true;
                fade(w, FADE_START, false, 0);
                change_to_preset(w);
                sc(w).preset_blend = q12(40.0);
                w.effects.ending.held = true;
                w.effects.ending.stage = 0;
                let at = w.harry.position;
                ending::start_sparks(w, at);
                next(w);
            }
            advance(w, 10.0, 155, 224, true, true);
            raise_preset(w, q12(3.0), false);
        }
        22 => {
            fade(w, FADE_AUTO, true, 0);
            raise_preset(w, q12(3.0), false);
        }
        23 | 24 => {
            if st == 23 {
                animate(w, Walker::Character(BLOODY), 9);
                animate(w, Walker::Harry, 51);
                animate(w, Walker::Character(CYBIL), 5);
                sc(w).preset_blend = q12(100.0);
                environment::set_presets(w, 9, 9);
                sc(w).track = ENDAB;
                sc(w).time = q12(61.0);
                sc(w).move_bar = true;
                w.harry.position[0] = q12(140.0);
                w.harry.position[2] = q12(-100.0);
                sc(w).move_sibyl = false;
                sc(w).move_hero = false;
                sc(w).other = 0;
                w.harry.anim.visible = false;
                fade(w, FADE_START, false, 0);
                let at = w.harry.position;
                ending::start_sparks(w, at);
                next(w);
            }
            advance(w, 10.0, 61, 77, false, true);
        }
        25 | 26 => {
            if st == 25 {
                animate(w, Walker::Character(BLOODY), 10);
                next(w);
            }
            advance(w, 10.0, 61, 84, false, true);
        }
        27 | 28 => {
            if st == 27 {
                w.effects.ending.stage = 0;
                ending::release_particles(w);
                ending::unfreeze_sparks(w);
                w.effects.ending.held = false;
                w.effects.ending.sparks_held = false;
                requests::stop(w, s, ENDING_SOUNDS[1]);
                play_everywhere(w, s, ENDING_SOUNDS[2]);
                next(w);
            }
            advance(w, 10.0, 61, 95, true, true);
        }
        29 => advance(w, 10.0, 96, 121, true, true),
        30 => fade(w, FADE_AUTO, true, 0),
        31 | 32 => {
            if st == 31 {
                sc(w).track = ENDAA;
                w.effects.ending.on = false;
                let at = w.harry.position;
                ending::start_sparks(w, at);
                requests::stop(w, s, ENDING_SOUNDS[2]);
                sc(w).move_bar = false;
                sc(w).move_sibyl = true;
                sc(w).move_hero = true;
                sc(w).time = q12(225.0);
                animate(w, Walker::Harry, 176);
                animate(w, Walker::Character(CYBIL), 2);
                sc(w).other = 0;
                sc(w).real = 1;
                w.harry.anim.visible = true;
                environment::set_presets(w, 9, 9);
                change_to_preset(w);
                fade(w, FADE_START, false, 0);
                sc(w).preset_blend = q12(80.0);
                next(w);
            }
            advance(w, 10.0, 225, 259, true, true);
            raise_preset(w, q12(10.0), true);
        }
        33 => {
            advance(w, 10.0, 260, 325, false, true);
            raise_preset(w, q12(10.0), true);
        }
        34 | 35 => {
            if st == 34 {
                fade(w, FADE_START, false, FADE_SCREEN_BORDERS);
                next(w);
            }
            fade_at(w, FADE_AUTO, true, FADE_WHITE, q12(0.4));
            advance(w, 10.0, 260, 340, true, false);
        }
        _ => {
            sc(w).real = 0;
            w.effects.ending.on = false;
            w.states.play_steps[0] = 0;
            sc(w).preset_blend = q12(100.0);
            sc(w).scene_step += 1;
            harry::unfreeze(w, s, 0);
            crate::set_play_state(w, PlayState::Gameplay);
            remove_character(w, CYBIL);
        }
    }
    if w.effects.ending.on {
        if matches!(w.effects.ending.stage, 0 | 1) {
            if w.effects.ending.stage == 0 {
                w.effects.ending.stage = 1;
            }
            if !w.effects.ending.sparks_held {
                maybe_spark(w, s, 0x70);
            }
        }
        if w.effects.ending.on {
            run_events(w, CYBIL_ESCAPE_EVENTS, |sc| &mut sc.last_cybil_escape);
        }
    }
    let st = step(w);
    w.effects.ending.flash = if (1..7).contains(&st) { 3 } else { 0 };
}

/// Cybil's part after the goodbye (the bad+ ending): ENDC's timeline.
fn cybil_scene(w: &mut World, s: &mut Services<'_>) {
    let st = step(w);
    match st {
        0 => {
            if !finish_loads(w, s) {
                return;
            }
            sc(w).track = ENDC;
            clear_character(w, CYBIL, ENDING_CYBIL);
            sc(w).move_sibyl = true;
            sc(w).voice_line = 0;
            w.harry.anim.visible = false;
            events::animate(w, AnimCommand::Unlock, Walker::Harry, 0, false);
            sc(w).time = 0;
            let at = w.harry.position;
            ending::start_sparks(w, at);
            ending::start_particles(w);
            w.effects.ending.stage = 0;
            w.effects.ending.on = true;
            w.environment.attachment.strength = q12(0.7) as i16;
            next(w);
        }
        1 | 2 => {
            if st == 1 {
                animate(w, Walker::Character(CYBIL), 26);
                fade(w, FADE_START, false, 0);
                next(w);
            }
            advance(w, 10.0, 0, 23, true, true);
        }
        3 | 4 => {
            if st == 3 {
                ending::clear_sparks(w);
                next(w);
            }
            advance(w, 10.0, 24, 39, true, true);
        }
        5 | 6 => {
            if st == 5 {
                animate(w, Walker::Character(CYBIL), 25);
                animate(w, Walker::Harry, 173);
                next(w);
            }
            advance(w, 10.0, 40, 122, true, true);
        }
        7 => {
            sc(w).time = q12(123.0);
            w.harry.anim.visible = true;
            events::wait(w, q12(1.0), false);
        }
        8 | 9 => {
            if st == 8 {
                animate(w, Walker::Harry, 172);
                animate(w, Walker::Character(CYBIL), 28);
                next(w);
            }
            advance(w, 10.0, 124, 162, false, true);
        }
        10 => {
            say(w, s, 98, &CYBIL_VOICES);
            advance(w, 10.0, 124, 400, true, false);
        }
        11 => advance(w, 10.0, 124, 258, false, true),
        12 => {
            advance(w, 10.0, 124, 400, true, false);
            if sc(w).time > q12(375.0) {
                fade_at(w, FADE_AUTO, true, FADE_BLACK, q12(0.3));
            }
        }
        _ => {
            sc(w).scene_step += 1;
            stop_all_ending_sounds(w, s);
            w.effects.ending.on = false;
            fade(w, FADE_START, false, FADE_SCREEN_BORDERS);
            harry::unfreeze(w, s, 0);
            crate::set_play_state(w, PlayState::Gameplay);
            remove_character(w, CYBIL);
        }
    }
    if w.effects.ending.on {
        if matches!(w.effects.ending.stage, 0 | 1) {
            maybe_spark(w, s, 0x70);
        }
        if w.effects.ending.on {
            run_events(w, CYBIL_PART_EVENTS, |sc| &mut sc.last_cybil);
        }
    }
}

// ---- After the ending ---------------------------------------------------------------------------------------------

/// The staff roll: Harry frozen; for the bad endings the roll's file read and started for the ending; then the credits' end
/// awaited, and flag 588.
fn staff_roll(w: &mut World, s: &mut Services<'_>) {
    match step(w) {
        0 | 1 => {
            if step(w) == 0 {
                harry::freeze(w, s);
                harry::lock_animation(w);
                let ending = sc(w).ending;
                if ending == 1 || ending == 2 {
                    w.states.play_steps[0] = 3;
                    return;
                }
                credits::load_roll(w, s);
                crate::next_play_step(w);
            }
            if w.files.length() == 0 {
                let ending = sc(w).ending;
                credits::prepare_roll(w, s, ending);
                crate::next_play_step(w);
            }
        }
        2 => {
            if credits::start_song(w, s) {
                crate::next_play_step(w);
            }
        }
        3 => {
            if credits::fade_to_roll(w, s) {
                set_story_flag(w, STAFF_ROLL_OVER);
                crate::set_play_state(w, PlayState::Gameplay);
            }
        }
        _ => {}
    }
}

/// The game cleared: the picture held black, Harry frozen, the save screen's music; then the save marked for Next Fear,
/// its clear count up (1 to 99), the ending reached recorded, the save's place Next Fear; the status menu.
fn game_cleared(w: &mut World, s: &mut Services<'_>) {
    w.fade.status = FADED_OUT;
    match step(w) {
        0 => {
            harry::freeze(w, s);
            harry::lock_animation(w);
            crate::next_play_step(w);
        }
        1 => requests::crossfade_to(w, s, CLEARED_MUSIC),
        2 => {
            let ending = sc(w).ending;
            record_cleared(w, 1 << (ending - 1));
            w.save.next_fear = true;
            crate::set_play_state(w, PlayState::StatusMenu);
        }
        _ => {}
    }
}

/// The clear count up (1 to 99), the ending's bit in the save and in the options' extras, the save's place Next Fear (the
/// UFO ending records the same way).
pub fn record_cleared(w: &mut World, bit: i32) {
    let times = (w.save.stats.games_cleared as i32 + 1).clamp(1, 99) as u8;
    w.save.stats.games_cleared = times;
    w.save.stats.ending_reached = bit as i8;
    w.save.stats.endings_cleared |= bit as u8;
    w.options.extras_unlocked |= bit as u8;
    crate::settings::keep_at_once(w);
    w.save.location = NEXT_FEAR;
}

// ---- The room ------------------------------------------------------------------------------------------------------

/// The room set up: the scenery's and the cutscene models' names and places, the light hanging on nothing over the room
/// pointing down at double strength (no lens flare on it), the ending reached, every track read, the effect off.
pub fn init_world_objects(w: &mut World, s: &mut Services<'_>) {
    ending::reset(w);
    let e = if flag(w, CYBIL_SAVED) { 1 } else { 2 } + if flag(w, VIAL_FOUND) { 0 } else { 2 };
    let models = [REAL_HIDE, URA_HIDE, UNDER_HIDE, BABY_HIDE, BIN_HIDE, NU_HIDE].map(|n| map::set_model_name(w, n));
    let scene = sc(w);
    scene.ending = e;
    scene.scene_step = 0;
    scene.scrolled = 0;
    scene.track = "";
    scene.time = -1;
    scene.models = models;
    scene.baby_place = [q12(140.0), 0, q12(-100.0)];
    scene.baby_angles = [0; 3];
    scene.bin_place = [q12(140.0), 0, q12(-100.0)];
    scene.bin_angles = [0; 3];
    w.environment.attachment = environment::Attachment { strength: q12(2.0) as i16, bone: None, turn_bone: None, place: LIGHT_PLACE, angles: [LIGHT_DOWN, 0, 0] };
    read_tracks(w, s);
}

/// Every ending's track asked as the room is set up, once a session (no file buffer to reuse): one kept or being read
/// already is not asked again.
fn read_tracks(w: &mut World, s: &mut Services<'_>) {
    for name in TRACKS {
        let scene = sc(w);
        if scene.tracks.iter().any(|t| t.0 == name) || scene.reads.iter().any(|r| r.0 == name) {
            continue;
        }
        let full = format!("cutscenes/{name}");
        let asked = w.files.request_record::<Cutscene>(s.loads, &full);
        sc(w).reads.push((name, asked.load));
    }
}

/// Tracks in, kept.
fn take_tracks(w: &mut World, s: &mut Services<'_>) {
    let mut i = 0;
    while i < sc(w).reads.len() {
        let (name, load) = sc(w).reads[i];
        if !s.loads.is_done(load) {
            i += 1;
            continue;
        }
        sc(w).reads.remove(i);
        if let Some(t) = s.loads.take::<Cutscene>(load) {
            sc(w).tracks.push((name, t));
        }
    }
}

/// Each frame: the bin turning (a full turn in 3.6 seconds) and the cutscene models drawn when on; during the fight the
/// fight's camera on the boss (the Incubus with the vial, else the Incubator); the sceneries' scrolling.
pub fn update_world_objects(w: &mut World, s: &mut Services<'_>) {
    take_tracks(w, s);
    if sc(w).move_bin {
        let turn = sc(w).bin_turn;
        sc(w).bin_angles = [turn, 0, 0];
        let (m, p, a) = (sc(w).models[BIN_MODEL], sc(w).bin_place, sc(w).bin_angles);
        map::add_object(w, m, p, a);
        let dt = w.clock.delta_time;
        sc(w).bin_turn = turn.wrapping_sub((dt.wrapping_shl(12) / BIN_TURN_TIME) as i16);
    }
    if sc(w).show_nu {
        let m = sc(w).models[NU_MODEL];
        map::add_object(w, m, NU_PLACE, [0, NU_TURN, 0]);
    }
    if sc(w).move_baby {
        let (m, p, a) = (sc(w).models[BABY_MODEL], sc(w).baby_place, sc(w).baby_angles);
        map::add_object(w, m, p, a);
    }
    super::before_fight::camera_in_fight(w, s);
    if sc(w).real != 0 || sc(w).other != 0 {
        scroll_scenery(w);
    }
}

/// The sceneries shown scrolling past: each drawn three times, 20 m apart along z, moving back 2.67 m a second (held while the
/// other world's is 2), wrapping after 20 m; the collision triggers of the shown scenery on.
fn scroll_scenery(w: &mut World) {
    let dt = w.clock.delta_time;
    if sc(w).other != 2 {
        sc(w).scrolled = sc(w).scrolled.wrapping_add(maths::mul_fixed(dt, q12(2.67)));
    }
    if sc(w).scrolled > SCROLL_LENGTH {
        sc(w).scrolled -= SCROLL_LENGTH;
        sc(w).scenery_wraps = sc(w).scenery_wraps.wrapping_add(1);
    }
    let (real, other, under, models, scrolled, wraps) = (sc(w).real, sc(w).other, sc(w).under, sc(w).models, sc(w).scrolled, sc(w).scenery_wraps);
    for i in 0..3 {
        let tiles = match i {
            0 => 0,
            1 => -1,
            _ => 1,
        };
        let z = SCROLL_PLACE[2].wrapping_sub(scrolled).wrapping_add(tiles * SCROLL_LENGTH);
        let place = [SCROLL_PLACE[0], SCROLL_PLACE[1], z];
        // Which copy it is, for the drawing: at a wrap every copy steps forward one tile, so the copy a tile back after it
        // is the one that was here (the wraps added), and the one coming in at the front takes a number no copy had.
        let copy = (wraps as i32).wrapping_add(tiles) as u8 as usize;
        if real != 0 {
            map::add_one_of(w, models[0], copy, place, [0; 3]);
        }
        if other != 0 {
            map::add_one_of(w, models[1], copy, place, [0; 3]);
        }
        if under != 0 {
            map::add_one_of(w, models[2], copy, place, [0; 3]);
        }
    }
    w.map.physics.clear_flag_bits(ALL_TRIGGERS);
    if real != 0 {
        w.map.physics.set_flag_bits(REAL_TRIGGERS);
    }
    if other != 0 {
        w.map.physics.set_flag_bits(OTHER_TRIGGERS);
    }
}

/// The hand-over of the effects.
pub fn hand_over(w: &World, scene: &mut engine::scene::Frame) {
    ending::hand_over(w, scene);
}

/// The track named `name` kept, if it is in.
fn track<'a>(w: &'a World, name: &str) -> Option<&'a Cutscene> {
    w.effects.ending.scene.tracks.iter().find(|t| t.0 == name).map(|t| &t.1)
}

/// While a cutscene runs: the movers placed from the track, the camera warped along it, the light at its track and aimed at
/// its target's.
pub(super) fn cutscene_tracks(w: &mut World, s: &mut Services<'_>) {
    take_tracks(w, s);
    let time = sc(w).time;
    let name = sc(w).track;
    if time < 0 {
        return;
    }
    let Some(t) = track(w, name) else { return };
    let t: Cutscene = t.clone();
    let scene = sc(w);
    let movers = [
        (scene.move_sibyl, SIBYL, CYBIL),
        (scene.move_daria, DARIA, DAHLIA),
        (scene.move_arsia, ARSIA, BOSS),
        (scene.move_kau, KAU, KAUFMANN),
        (scene.move_mar, MAR, BOSS_INCUBATOR),
        (scene.move_bar, BAR, BLOODY),
        (scene.move_litl, LITL, CYBIL),
        (scene.move_bos, BOS, BOSS),
    ];
    let (hero, bin, baby) = (scene.move_hero, scene.move_bin, scene.move_baby);
    if hero {
        if let Some((p, r)) = cutscene::character(&t, HERO, time) {
            w.harry.position = p;
            w.harry.rotation = r;
        }
    }
    for (on, id, who) in movers {
        if on {
            if let Some((p, r)) = cutscene::character(&t, id, time) {
                if let Some(c) = w.chars.list.get_mut(who) {
                    c.position = p;
                    c.rotation = r;
                }
            }
        }
    }
    if bin {
        if let Some((p, r)) = cutscene::character(&t, BIN_TRACK, time) {
            sc(w).bin_place = p;
            sc(w).bin_angles = r;
        }
    }
    if baby {
        if let Some((p, r)) = cutscene::character(&t, BABY_TRACK, time) {
            sc(w).baby_place = p;
            sc(w).baby_angles = r;
        }
    }
    let (at, along) = (cutscene::camera_at(&t, time), crate::camera::Along::track(&t, time));
    w.camera.set_projection(at.projection as i16);
    w.camera.move_along(at.position, None, along);
    w.camera.look_along(at.look_at, None, along);
    let light = cutscene::character(&t, LIGHT, time);
    let aim = cutscene::character(&t, L_INT, time);
    if let (Some((from, _)), Some((to, _))) = (light, aim) {
        let attachment = &mut w.environment.attachment;
        attachment.place = from;
        let dy = to[1].wrapping_sub(from[1]);
        let dx = to[0].wrapping_sub(from[0]);
        let dz = to[2].wrapping_sub(from[2]);
        let level = crate::maps::distance_q6(dx, dz);
        attachment.angles = [maths::atan2(dy, level).wrapping_neg() as i16, maths::atan2(dx, dz) as i16, 0];
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::chars::testing::with_services;
    use crate::events::testing::world;
    use crate::records::maps::Map;

    fn no_records() -> PathBuf {
        std::env::temp_dir().join(format!("sh-endings-none-{}", std::process::id()))
    }

    fn the_world() -> World {
        let mut w = world(Map { name: "map7_s03".into(), ..Map::default() });
        w.map.name = "map7_s03".into();
        // The roll's facts the scenes read: an ending's song and length, and lines to space.
        let credits = &mut std::sync::Arc::make_mut(&mut w.data).credits;
        credits.rolls = vec![Default::default(); 6];
        credits.lines = vec![Vec::new(); 400];
        w
    }

    fn frame(w: &mut World, s: &mut Services<'_>, f: impl FnOnce(&mut World, &mut Services<'_>)) {
        s.loads.settle();
        w.files.new_frame();
        f(w, s);
        w.files.finish_in(s.loads, s.textures);
    }

    /// The ending as the game chooses it: 449 Cybil saved, 391 the vial.
    #[test]
    fn the_ending_is_chosen() {
        let dir = no_records();
        with_services(&dir, |s| {
            for (cybil, vial, ending) in [(true, true, 1), (false, true, 2), (true, false, 3), (false, false, 4)] {
                let mut w = the_world();
                if cybil {
                    set_story_flag(&mut w, CYBIL_SAVED);
                }
                if vial {
                    set_story_flag(&mut w, VIAL_FOUND);
                }
                init_world_objects(&mut w, s);
                assert_eq!(w.effects.ending.scene.ending, ending, "cybil {cybil} vial {vial}");
            }
        });
    }

    /// The game cleared: the count up to 99, the ending's bit, the place, the status menu.
    #[test]
    fn the_game_cleared() {
        let dir = no_records();
        with_services(&dir, |s| {
            let mut w = the_world();
            w.effects.ending.scene.ending = 3;
            w.save.stats.games_cleared = 99;
            w.states.play_steps[0] = 2;
            frame(&mut w, s, |w, s| game_cleared(w, s));
            assert_eq!(w.save.stats.games_cleared, 99);
            assert_eq!(w.save.stats.ending_reached, 4);
            assert_eq!(w.save.stats.endings_cleared, 4);
            assert_eq!(w.options.extras_unlocked, 4);
            assert_eq!(w.save.location, 24);
            assert!(w.save.next_fear);
            assert_eq!(w.states.play_state, PlayState::StatusMenu);
        });
    }

    /// Both escapes run through their steps with no track in and no file waiting; each ends with the play state back. (The
    /// goodbye and Cybil's part wait on spoken lines and an animation, which need the real place.)
    #[test]
    fn the_scenes_run_to_their_end() {
        let dir = no_records();
        for (ending, cybil, index) in [(1, true, 4), (2, false, 4)] {
            with_services(&dir, |s| {
                let mut w = the_world();
                if cybil {
                    set_story_flag(&mut w, CYBIL_SAVED);
                }
                w.effects.ending.scene.ending = ending;
                w.clock.delta_time = 4096;
                crate::set_play_state(&mut w, PlayState::EventCall);
                let mut frames = 0;
                // The scene runs up to the roll's song, which only a playing sound device starts.
                while w.states.play_state != PlayState::Gameplay && w.credits.song_step != 2 && frames < 200_000 {
                    frame(&mut w, s, |w, s| {
                        event(w, s, index);
                        w.fade.status = if frames % 3 == 0 { 5 } else { 1 };
                        w.states.play_steps[1] = w.states.play_steps[1].max(0);
                        // A wait's time counted down, the step's own fade seen done.
                        w.states.play_steps[2] = 1;
                    });
                    frames += 1;
                }
                assert!(frames < 200_000, "ending {ending} function {index} ran 200000 frames");
            });
        }
    }

    /// The room entered again asks no track it keeps or is reading already: the nine are read once a session.
    #[test]
    fn the_tracks_are_read_once() {
        let dir = no_records();
        with_services(&dir, |s| {
            let mut w = the_world();
            init_world_objects(&mut w, s);
            assert_eq!(sc(&mut w).reads.len(), 9);
            init_world_objects(&mut w, s);
            assert_eq!(sc(&mut w).reads.len(), 9, "asked again while being read");
            sc(&mut w).reads.clear();
            for name in TRACKS {
                sc(&mut w).tracks.push((name, Cutscene::default()));
            }
            init_world_objects(&mut w, s);
            assert!(sc(&mut w).reads.is_empty(), "asked again while kept");
            assert_eq!(sc(&mut w).tracks.len(), 9);
        });
    }

    /// The scrolling scenery's copies keep their ids across the wrap: each id stays with its copy, moved by the scroll's
    /// step only, and the copy coming in takes an id no copy had the step before (the drawing blends each id from its place
    /// the step before; the map's objects' ids as `map::objects::draw_all` gives them).
    #[test]
    fn the_scrolling_scenery_keeps_its_ids_across_the_wrap() {
        let mut w = the_world();
        let models = [REAL_HIDE, URA_HIDE, UNDER_HIDE].map(|n| map::set_model_name(&mut w, n));
        map::take_all_as_found(&mut w);
        sc(&mut w).models[..3].copy_from_slice(&models);
        (sc(&mut w).real, sc(&mut w).other) = (1, 1);
        w.clock.delta_time = 68;
        let ids = |w: &mut World| {
            let frame = std::mem::take(&mut w.map.objects.frame);
            let mut out: Vec<((usize, u16, usize), i32)> = Vec::new();
            for o in &frame {
                let number = o.which.number.map_or_else(|| frame.iter().take_while(|x| !std::ptr::eq(*x, o)).filter(|x| x.model == o.model && x.which == o.which).count(), usize::from);
                out.push(((o.model, o.which.call, number), o.z));
            }
            out
        };
        sc(&mut w).scrolled = SCROLL_LENGTH - 200;
        scroll_scenery(&mut w);
        let before = ids(&mut w);
        assert_eq!(before.len(), 6);
        scroll_scenery(&mut w);
        assert!(sc(&mut w).scrolled < 200, "the scroll wrapped");
        let after = ids(&mut w);
        let step = maths::mul_fixed(68, q12(2.67)) >> 4;
        for (id, z) in &after {
            if let Some((_, was)) = before.iter().find(|(i, _)| i == id) {
                assert!((z - was).abs() <= step + 1, "{id:?} drawn from {was} to {z}");
            }
        }
        assert_eq!(after.iter().filter(|(id, _)| before.iter().all(|(i, _)| i != id)).count(), 2, "one copy coming in of each scenery");
    }
}
