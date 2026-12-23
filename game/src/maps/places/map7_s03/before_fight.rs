// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! The scene before the last fight and the fight's camera (map7_s03): the place's event function 2, run as Harry comes
//! through the last door.
//!
//! The story here: Dahlia stands by Alessa in her chair. If Cybil was saved she is there first: she talks, draws on
//! Dahlia, and Dahlia's blast throws her down (`dahlia_strikes_cybil`). Then Dahlia's speech; Alessa and the child are
//! made one in the light and the Incubator stands in her place (`dahlia_scene`). With the vial, Kaufmann comes in and
//! throws it: the bin turns, the vial bursts at the Incubator, and the Incubus comes out of her back and kills Dahlia
//! (`kaufmann_and_the_vial`). Without it the Incubator awakens and kills Dahlia (`incubator_awakens`). Then the fight starts,
//! against the Incubus (the vial) or the Incubator, under the fight's camera (`boss_view_camera`).
//!
//! The skip button, pressed in the scene, fades out and puts the boss in place as the scene's end would have
//! (`place_boss`).
//!
//! Each part is a play state's function run once a frame through its steps along a track's timeline, as the endings are
//! (`endings`, which holds the room's values and moves the tracks' characters).
//!
//! Facts: Version 1's maps/map7_s03.rs (`before_last_fight`, `place_boss`, `dahlia_scene`, `incubator_awakens`,
//! `dahlia_strikes_cybil`, `kaufmann_and_the_vial`, `boss_view_camera`: their branches, order and values), the four voice
//! tables from the place's file (its bytes 0x241F0, 0x24204, 0x2423C, 0x24314).
//!
//! Who decided what: the steps, flags, animations, times, sounds and their order, the game's. The console's, removed
//! (GUARD.md question 3): the model slots and their freeing (a kind's model is loaded or not), the file buffers the tracks
//! were read into and their reads in the middle of the scene (every track is read as the room is set up), the textures'
//! reads to their pages (each drawing names its picture). A step that waits for loads holds the step, as the endings' do.
//! The Incubator's awakening state the skip's set-up asks for is not run: the fight's start replaces it in the same call
//! (`chars::incubator`, its states 4 and 6).

use engine::Services;

use super::endings::{
    BLOODY, BLOODY_INCUBATOR, BOSS, BOSS_INCUBATOR, CYBIL, DAHLIA, ENDING_CYBIL, ENDING_KAUFMANN, INCUBATOR, INCUBUS, KAUFMANN, LAST3, LAST5, LAST12,
    STOP_VOICE, advance, animate, clear_character, cutscene_tracks, fade, finish_loads, flag, load_ending_character, next, remove_character, say, sc,
    set_visible, step,
};
use super::{beams, heat};
use crate::camera::flag as camera_flag;
use crate::effects::blood::{self, Who};
use crate::effects::{bolts, ending};
use crate::events::{self, AnimCommand, BORDERS_SHOWN, FADE_AUTO, FADE_START, Walker, set_story_flag};
use crate::maps::clear_story_flag;
use crate::maps::shared::skip_pressed;
use crate::maths::{self, Vector};
use crate::play::SESSION_CUTSCENE;
use crate::sound::requests;
use crate::{PlayState, World, chars, harry, items, map, sound};

const fn q12(x: f32) -> i32 {
    (x * 4096.0) as i32
}

const fn deg(degrees: f32) -> i16 {
    (degrees / 360.0 * 4096.0) as i32 as i16
}

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// The vial found (391); Cybil saved (449); the scene running, read by Nowhere's music (576, with 575 and 591 to 593); the
/// fight on (577); the Incubus beaten (578); the Incubator beaten (582).
const VIAL_FOUND: i32 = 391;
const CYBIL_SAVED: i32 = 449;
const FLAG_575: i32 = 575;
const CUTSCENE_RUNNING: i32 = 576;
const FIGHT_ON: i32 = 577;
const BOSS_BEATEN: i32 = 578;
const FLAG_582: i32 = 582;
const FLAG_591: i32 = 591;
const FLAG_592: i32 = 592;
const FLAG_593: i32 = 593;

// ---- The characters, sounds and lines -------------------------------------------------------------------------------

/// The ending's Dahlia, Alessa and the little Incubus (the others are the endings').
const ENDING_DAHLIA: i32 = chars::npc::ENDING_DAHLIA;
const ALESSA: i32 = chars::npc::ALESSA;
const LITTLE_INCUBUS: i32 = 41;
/// Alessa's and the little Incubus's places among the characters (the boss's and Cybil's).
const ALESSA_PLACE: usize = BOSS;
const LITTLE: usize = CYBIL;

/// The fight's song; Kaufmann's.
const FIGHT_MUSIC: i32 = 40;
const KAUFMANN_MUSIC: i32 = 29;
/// Dahlia's last line and the Incubator's, streamed; the sound of Dahlia's entrance and its loudness.
const DAHLIA_LAST_LINE: i32 = 4696;
const INCUBATOR_LINE: i32 = 4702;
const DAHLIA_ENTRANCE: i32 = 1670;
const DAHLIA_ENTRANCE_LOUDNESS: i32 = 200;
/// Harry's animation: played to its end.
const PLAYBACK_END: i32 = 1;

/// The voice commands of Cybil's part, Dahlia's, Kaufmann's and the awakening's lines.
const CYBIL_PART_VOICES: [u16; 9] = [4724, 4750, 4723, 4706, 4764, 4700, 4796, 4775, 4807];
const DAHLIA_VOICES: [u16; 27] = [
    4811, 4717, 4773, 4787, 4725, 4783, 4761, 4804, 4736, 4813, 4805, 4748, 4730, 4763, 4738, 4707, 4744, 4754, 4737, 4766, 4715, 4757, 4760, 4727,
    4726, 4709, 4735,
];
const KAUFMANN_VOICES: [u16; 21] =
    [4786, 4782, 4812, 4802, 4801, 4793, 4729, 4752, 4781, 4771, 4741, 4759, 4749, 4800, 4785, 4792, 4772, 4697, 4770, 4799, 4747];
/// The awakening's six, for its seven messages: 74 to 78 take one each, 79 runs on in 78's line (its text's timer is
/// of the kind that asks none, `STREAMED_VOICE`), so the wordless 80, Dahlia burning, takes the sixth.
const AWAKENING_VOICES: [u16; 6] = [4756, 4758, 4791, 4740, 4705, 4695];

/// The scene's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The blast and the vial's burst.
    pub heat: heat::Heat,
    /// The boss's model: 0 not asked, 1 asked by the scene, 2 set up; asked by the skip's set-up.
    boss_model: u8,
    boss_asked: bool,
    /// How many of the beams' scenes Dahlia's part has started along its timeline.
    beam_scenes_done: u8,
    /// The sparks' bolts run in Dahlia's part.
    pull_on: bool,
    /// The picture trails (Cybil's part).
    trail_on: bool,
    /// Harry's first animation of Dahlia's part seen at its end.
    harry_played: bool,
}

fn before(w: &mut World) -> &mut State {
    &mut sc(w).before
}

fn light(w: &mut World, strength: f32) {
    w.environment.attachment.strength = q12(strength) as i16;
}

fn place_of(w: &World, who: usize) -> Vector {
    w.chars.list.get(who).map_or([0; 3], |c| c.position)
}

/// The scene's step set without its timers touched, as the game writes it at a part's end.
fn first_step(w: &mut World) {
    w.states.play_steps[0] = 0;
}

// ---- The fight's camera ---------------------------------------------------------------------------------------------

/// During the fight: the fight's camera on the boss (the Incubus with the vial, else the Incubator).
pub(super) fn camera_in_fight(w: &mut World, s: &mut Services<'_>) {
    if flag(w, FIGHT_ON) && !flag(w, BOSS_BEATEN) && !flag(w, FLAG_582) {
        let boss = if flag(w, VIAL_FOUND) { BOSS } else { BOSS_INCUBATOR };
        boss_view_camera(w, s, boss, false);
    }
}

/// While the view button is held (or not, with the view control reversed) and the view from Harry's eyes is not chosen: the
/// camera 1.5 m before Harry and 2.5 m further from the boss in place `boss`, looking at a point 1 m from it toward Harry
/// (its height by the boss: the Incubus's look height, else 0.8 m; just above the ground on a `warp`), jumping there on a
/// `warp`. Otherwise the camera goes back to its own work.
fn boss_view_camera(w: &mut World, s: &mut Services<'_>, boss: usize, warp: bool) {
    let (boss_at, boss_kind) = w.chars.list.get(boss).map_or(([0; 3], 0), |c| (c.position, c.kind));
    let [hx, _, hz] = w.harry.position;
    let toward_harry = maths::atan2(hx.wrapping_sub(boss_at[0]), hz.wrapping_sub(boss_at[2]));
    let held = w.camera.flags & camera_flag::VIEW_HELD != 0;
    let reversed = w.options.view_reversed;
    let turned = ((reversed && !held) || (!reversed && held)) && !w.options.self_view;
    if !turned {
        let height = w.view.screen.height as i32;
        w.camera.back_to_auto(false, height);
        return;
    }
    let heading = w.harry.rotation[1] as i32;
    let sin = |a: i32| maths::sin(&w.data, a);
    let cos = |a: i32| maths::cos(&w.data, a);
    let incubus = boss_kind == INCUBUS;
    let camera: Vector = [
        hx.wrapping_add(sin(heading).wrapping_mul(q12(1.5)) >> 12).wrapping_add(sin(toward_harry).wrapping_mul(q12(2.5)) >> 12),
        if incubus { q12(-1.4) } else { q12(-2.3) },
        hz.wrapping_add(cos(heading).wrapping_mul(q12(1.5)) >> 12).wrapping_add(cos(toward_harry).wrapping_mul(q12(2.5)) >> 12),
    ];
    let target: Vector = [
        boss_at[0].wrapping_add(sin(toward_harry)),
        if warp {
            q12(-0.002)
        } else if incubus {
            w.camera.look_y()
        } else {
            q12(-0.8)
        },
        boss_at[2].wrapping_add(cos(toward_harry)),
    ];
    w.camera.move_to(camera, None, warp);
    w.camera.look_at(target, None, warp);
    if warp {
        crate::camera::follow_harry(w, s);
    }
}

// ---- The scene ------------------------------------------------------------------------------------------------------

/// Entering the last room: the scene before the last fight. The skip button jumps to its end from scene steps 1 to 3. Step 0
/// sets it up; 1-2 Dahlia's part (Cybil saved: `dahlia_strikes_cybil` first); 3 Kaufmann's (with the vial) or the
/// Incubator's awakening; 5-7 (the skip's) the fade out and the fight's music, 8 the boss put in place; then the fight
/// starts, the camera turned to the boss.
pub(super) fn before_last_fight(w: &mut World, s: &mut Services<'_>) {
    let scene = sc(w).scene_step;
    if scene > 0 && scene < 4 && skip_pressed(w) {
        sc(w).scene_step = 5;
        clear_story_flag(w, CUTSCENE_RUNNING);
        requests::request(w, s, STOP_VOICE);
    }
    let scene = sc(w).scene_step;
    match scene {
        0 | 1 => {
            if scene == 0 {
                // The scene's first track in (read as the room was set up).
                if w.files.length() != 0 {
                    return;
                }
                set_up(w, s);
            }
            if flag(w, CYBIL_SAVED) {
                dahlia_strikes_cybil(w, s);
            } else {
                sc(w).scene_step += 1;
                dahlia_scene(w, s);
            }
        }
        2 => dahlia_scene(w, s),
        3 => {
            if flag(w, VIAL_FOUND) {
                kaufmann_and_the_vial(w, s);
            } else {
                incubator_awakens(w, s);
            }
        }
        5..=7 => {
            if scene == 5 {
                fade(w, FADE_START, true, 0);
                if flag(w, VIAL_FOUND) {
                    sc(w).scene_step += 1;
                    crate::set_play_step_at(w, 0, 0);
                } else {
                    sc(w).scene_step += 2;
                }
            }
            if scene == 7 {
                if crate::fade::faded_out(w) {
                    sc(w).scene_step += 1;
                }
            } else {
                requests::crossfade_to(w, s, FIGHT_MUSIC);
                if step(w) != 0 {
                    sc(w).scene_step += 1;
                }
            }
        }
        _ => {
            if scene == 8 && !place_boss(w, s) {
                cutscene_tracks(w, s);
                return;
            }
            harry::unfreeze(w, s, 1);
            crate::set_play_state(w, PlayState::Gameplay);
            let height = w.view.screen.height as i32;
            w.camera.back_to_auto(true, height);
            if flag(w, VIAL_FOUND) {
                chars::incubus::start_fight(w, BOSS);
            } else {
                chars::incubator::set_fight(w, true);
                chars::incubator::start_fight(w, BOSS_INCUBATOR);
            }
            set_story_flag(w, FIGHT_ON);
            fade(w, FADE_START, false, 0);
            fade(w, FADE_START, false, 2);
            sc(w).time = -1;
            items::held::show(w, true);
            harry::restore_weapon(w);
            requests::request(w, s, STOP_VOICE);
            boss_view_camera(w, s, BOSS, true);
            sc(w).scene_step = 0;
            light(w, 1.0);
        }
    }
    cutscene_tracks(w, s);
    if sc(w).move_mar && sc(w).scene_step == 3 && flag(w, VIAL_FOUND) {
        if let Some(c) = w.chars.list.get_mut(BOSS_INCUBATOR) {
            c.rotation[1] = c.rotation[1].wrapping_add(deg(180.0));
        }
    }
}

/// The scene set up: Harry frozen, the game saved, the room's light presets, no lens flare, every track off and only the
/// nurse's model shown, every model let go, the fade in, the borders, the first track from its start, Harry's hand empty,
/// the Incubator on its cutscene form; flags 576 and 591.
fn set_up(w: &mut World, s: &mut Services<'_>) {
    harry::freeze(w, s);
    crate::saves::autosave(w);
    w.environment.change_presets(&w.data.tables3d.light, 18, 18, None);
    w.environment.flare_off = true;
    let scene = sc(w);
    scene.move_sibyl = false;
    scene.move_daria = false;
    scene.move_arsia = false;
    scene.move_kau = false;
    scene.move_mar = false;
    scene.move_bar = false;
    scene.move_litl = false;
    scene.move_bos = false;
    scene.move_bin = false;
    scene.show_nu = true;
    scene.move_baby = false;
    scene.real = 0;
    scene.other = 0;
    scene.under = 0;
    scene.before.boss_model = 0;
    scene.before.boss_asked = false;
    scene.before.beam_scenes_done = 0;
    chars::free_models(w, s);
    crate::fade::fade_in_default_speed(w);
    w.events.borders.step = BORDERS_SHOWN;
    w.play.session_flags |= SESSION_CUTSCENE;
    sc(w).track = LAST12;
    sc(w).time = 0;
    items::held::show(w, false);
    harry::empty_hand(w);
    chars::incubator::set_fight(w, false);
    set_story_flag(w, CUTSCENE_RUNNING);
    set_story_flag(w, FLAG_591);
    sc(w).scene_step += 1;
}

/// The skip's set-up, scene step 8: every character removed; the boss's track and its model, the Incubus (place 2, its
/// track at 670) or the Incubator (place 4, its track at 68, on its fight form); only its track and Harry's on; the beams'
/// scene of the fight (none with the vial, else 6); the fade in. False while its model is not in.
/// The last fight's and the endings' effects' picture files (ELAST, ELAST2, EF1, ELAST3: the game's file numbers).
const EFFECT_PICTURE_FILES: [u32; 4] = [1834, 1835, 1833, 1836];

/// The effects' pictures read where Version 1 reads them (`load_effect_textures`: as the boss is placed, and at step 29
/// of Dahlia's scene), for the drawing, which alone holds them in ours: on the card long before the fight's flashes and
/// the endings' sprites name them. Version 1 reads them through its queue into the console's picture memory and waits
/// for it as the boss is placed; nothing of ours reads that memory, so the game's queue and steps stay as they were.
fn read_effect_pictures(w: &World, s: &mut Services<'_>) {
    for file in EFFECT_PICTURE_FILES {
        crate::files::read_for_drawing(w, s.loads, file);
    }
}

fn place_boss(w: &mut World, s: &mut Services<'_>) -> bool {
    for who in 0..6 {
        remove_character(w, who);
    }
    let kind = if flag(w, VIAL_FOUND) { INCUBUS } else { INCUBATOR };
    if before(w).boss_model != 2 {
        if before(w).boss_model == 0 && !before(w).boss_asked {
            chars::free_models(w, s);
            load_ending_character(w, s, kind, 1);
            before(w).boss_asked = true;
        }
        if !finish_loads(w, s) {
            return false;
        }
    } else if w.files.length() != 0 {
        return false;
    }
    read_effect_pictures(w, s);
    let scene = sc(w);
    scene.move_baby = false;
    scene.show_nu = false;
    scene.move_bin = false;
    scene.move_litl = false;
    scene.move_bar = false;
    scene.move_mar = false;
    scene.move_bos = false;
    scene.move_kau = false;
    scene.move_arsia = false;
    scene.move_daria = false;
    scene.move_sibyl = false;
    if flag(w, VIAL_FOUND) {
        sc(w).track = LAST3;
        clear_character(w, BOSS, INCUBUS);
        chars::incubus::appear(w, BOSS);
        sc(w).move_bos = true;
        sc(w).time = q12(670.0);
    } else {
        sc(w).track = LAST5;
        clear_character(w, BOSS_INCUBATOR, INCUBATOR);
        chars::incubator::set_fight(w, true);
        sc(w).move_mar = true;
        sc(w).time = q12(68.0);
    }
    sc(w).move_hero = true;
    w.harry.anim.visible = true;
    cutscene_tracks(w, s);
    sc(w).scene_step = 255;
    beams::set_scene(w, if flag(w, VIAL_FOUND) { -1 } else { 6 });
    fade(w, FADE_START, false, 0);
    true
}

// ---- Dahlia's part ---------------------------------------------------------------------------------------------------

/// Dahlia's part (the first track, 92 to 341): Dahlia and Alessa loaded unless Cybil's part did, Dahlia's lines (24 on),
/// her last line streamed, the Incubator loaded and standing where Alessa was in the light, the beams' scenes 1 to 3 and
/// the sparks' bolts set up; then a 4-second wait.
fn dahlia_scene(w: &mut World, s: &mut Services<'_>) {
    let st = step(w);
    'steps: {
        match st {
            0 => {
                sc(w).move_hero = true;
                before(w).pull_on = false;
                if !flag(w, CYBIL_SAVED) {
                    load_ending_character(w, s, ALESSA, 2);
                    load_ending_character(w, s, ENDING_DAHLIA, 3);
                    if !finish_loads(w, s) {
                        break 'steps;
                    }
                    clear_character(w, DAHLIA, ENDING_DAHLIA);
                    clear_character(w, ALESSA_PLACE, ALESSA);
                    sc(w).move_arsia = true;
                    sc(w).move_daria = true;
                }
                animate(w, Walker::Harry, 153);
                sc(w).voice_line = 0;
                before(w).harry_played = false;
                set_story_flag(w, FLAG_592);
                light(w, 0.8);
                next(w);
            }
            1 | 2 => {
                if st == 1 {
                    if !flag(w, CYBIL_SAVED) {
                        animate(w, Walker::Character(DAHLIA), 5);
                        animate(w, Walker::Character(ALESSA_PLACE), 10);
                    }
                    next(w);
                }
                fade(w, FADE_AUTO, false, 0);
                advance(w, 10.0, 92, 112, true, false);
            }
            3 => {
                say(w, s, 24, &DAHLIA_VOICES);
                advance(w, 10.0, 92, 112, true, false);
                if harry::map_animation_state(w) == PLAYBACK_END && !before(w).harry_played {
                    animate(w, Walker::Harry, 131);
                    before(w).harry_played = true;
                }
            }
            4 | 5 => {
                if st == 4 {
                    animate(w, Walker::Character(DAHLIA), 15);
                    next(w);
                }
                say(w, s, 30, &DAHLIA_VOICES);
                advance(w, 10.0, 113, 129, true, false);
            }
            6 => advance(w, 10.0, 113, 129, true, true),
            7 | 8 => {
                if st == 7 {
                    animate(w, Walker::Harry, 70);
                    load_ending_character(w, s, INCUBATOR, 1);
                    next(w);
                }
                advance(w, 10.0, 113, 134, false, true);
            }
            9 => {
                if map::chunks_loaded(w, s) {
                    next(w);
                }
            }
            10 | 11 => {
                if st == 10 {
                    animate(w, Walker::Harry, 51);
                    animate(w, Walker::Character(DAHLIA), 16);
                    next(w);
                }
                say(w, s, 31, &DAHLIA_VOICES);
                advance(w, 10.0, 135, 142, true, false);
            }
            12 => {
                say(w, s, 35, &DAHLIA_VOICES);
                advance(w, 10.0, 135, 142, true, false);
            }
            13 => {
                say(w, s, 44, &DAHLIA_VOICES);
                advance(w, 10.0, 135, 142, true, false);
            }
            14 | 15 => {
                if st == 14 {
                    animate(w, Walker::Character(DAHLIA), 6);
                    next(w);
                }
                say(w, s, 49, &DAHLIA_VOICES);
                advance(w, 8.5, 143, 207, true, false);
                clear_story_flag(w, CUTSCENE_RUNNING);
                set_story_flag(w, FLAG_593);
                set_story_flag(w, FLAG_575);
                if step(w) != 15 {
                    requests::request(w, s, STOP_VOICE);
                }
            }
            16 | 17 => {
                if st == 16 {
                    requests::request(w, s, DAHLIA_LAST_LINE);
                    next(w);
                }
                advance(w, 8.5, 143, 207, true, false);
                if requests::voice_line_playing(w) {
                    next(w);
                }
            }
            18..=20 => {
                if st == 18 {
                    advance(w, 8.5, 143, 207, true, false);
                    if !requests::voice_line_playing(w) {
                        break 'steps;
                    }
                    next(w);
                }
                if st <= 19 {
                    animate(w, Walker::Harry, 171);
                    animate(w, Walker::Character(DAHLIA), 18);
                    beams::set_scene(w, 1);
                    next(w);
                }
                advance(w, 10.0, 208, 231, true, true);
            }
            21 | 22 => {
                if st == 21 {
                    if !finish_loads(w, s) {
                        break 'steps;
                    }
                    sc(w).move_daria = false;
                    set_visible(w, DAHLIA, false);
                    clear_character(w, BOSS_INCUBATOR, INCUBATOR);
                    set_visible(w, BOSS_INCUBATOR, false);
                    next(w);
                }
                advance(w, 10.0, 232, 287, false, true);
                let time = sc(w).time;
                if time > q12(230.0) && before(w).beam_scenes_done == 0 {
                    set_visible(w, ALESSA_PLACE, false);
                    beams::set_scene(w, 2);
                    before(w).beam_scenes_done += 1;
                }
                if time > q12(260.0) && before(w).beam_scenes_done == 1 {
                    before(w).beam_scenes_done += 1;
                }
                if time > q12(285.0) && before(w).beam_scenes_done == 2 {
                    beams::set_scene(w, 3);
                    before(w).beam_scenes_done += 1;
                }
            }
            23 | 24 => {
                if st == 23 {
                    remove_character(w, ALESSA_PLACE);
                    sc(w).move_arsia = false;
                    sc(w).show_nu = false;
                    next(w);
                }
                advance(w, 10.0, 232, 292, false, true);
            }
            25 | 26 => {
                if st == 25 {
                    animate(w, Walker::Character(BOSS_INCUBATOR), 1);
                    sc(w).move_mar = true;
                    set_visible(w, BOSS_INCUBATOR, true);
                    let at = place_of(w, DAHLIA);
                    bolts::set_up_cutscene(w, s, at);
                    before(w).pull_on = true;
                    next(w);
                }
                advance(w, 10.0, 232, 332, false, true);
            }
            27 | 28 => {
                if st == 27 {
                    animate(w, Walker::Character(BOSS_INCUBATOR), 2);
                    next(w);
                }
                advance(w, 10.0, 232, 341, true, true);
            }
            29 | 30 => {
                if st == 29 {
                    sc(w).move_arsia = false;
                    read_effect_pictures(w, s);
                    next(w);
                }
                events::wait(w, q12(4.0), false);
            }
            _ => {
                first_step(w);
                sc(w).scene_step += 1;
            }
        }
    }
    if before(w).pull_on {
        bolts::update_cutscene(w, s);
    }
}

/// The Incubator's awakening (no vial; the boss's track, 0 to 68): the lines 74 to 80, the beams' scenes 4 and 5 with their
/// sparks, the glows on Dahlia's bones from step 5; the fade out; Dahlia removed.
fn incubator_awakens(w: &mut World, s: &mut Services<'_>) {
    let st = step(w);
    match st {
        0 | 1 => {
            if st == 0 {
                if w.files.length() != 0 {
                    return;
                }
                sc(w).track = LAST5;
                sc(w).time = 0;
                sc(w).voice_line = 0;
                animate(w, Walker::Harry, 51);
                beams::set_scene(w, 4);
                set_visible(w, DAHLIA, true);
                light(w, 0.8);
                next(w);
            }
            say(w, s, 74, &AWAKENING_VOICES);
        }
        2 => {
            say(w, s, 76, &AWAKENING_VOICES);
            sc(w).time = q12(1.0);
        }
        3 => {
            say(w, s, 78, &AWAKENING_VOICES);
            advance(w, 10.0, 2, 33, true, false);
        }
        4 | 5 => {
            if st == 4 {
                animate(w, Walker::Character(DAHLIA), 17);
                say(w, s, 80, &AWAKENING_VOICES);
                beams::set_scene(w, 5);
                ending::clear_bone_glows(w);
                ending::start_bone_glows(w);
                next(w);
            }
            advance(w, 10.0, 2, 41, true, true);
        }
        6 => advance(w, 10.0, 42, 68, true, true),
        7 => fade(w, FADE_AUTO, true, 0),
        _ => {
            first_step(w);
            sc(w).scene_step += 1;
            remove_character(w, DAHLIA);
            sc(w).move_daria = false;
        }
    }
    if (5..8).contains(&step(w)) {
        ending::draw_bone_glows(w, ENDING_DAHLIA);
    }
}

// ---- Cybil's part ----------------------------------------------------------------------------------------------------

/// Cybil saved, the scene's start (the first track, 0 to 91): the ending's Cybil, Dahlia and Alessa loaded and on their
/// tracks, Harry hidden; Cybil's lines (15, 21); Dahlia's blast at her (line 22), Cybil falling, a second's wait, then line
/// 23 with the picture trailing; the fade out. At the end Cybil removed, her track off, Harry shown again.
fn dahlia_strikes_cybil(w: &mut World, s: &mut Services<'_>) {
    if step(w) == 0 {
        before(w).trail_on = false;
    }
    if before(w).trail_on {
        crate::effects::draw_trail(w, 0);
    }
    let st = step(w);
    match st {
        0 => {
            sc(w).voice_line = 0;
            load_ending_character(w, s, ENDING_CYBIL, 1);
            load_ending_character(w, s, ALESSA, 2);
            load_ending_character(w, s, ENDING_DAHLIA, 3);
            if !finish_loads(w, s) {
                return;
            }
            clear_character(w, CYBIL, ENDING_CYBIL);
            clear_character(w, DAHLIA, ENDING_DAHLIA);
            clear_character(w, ALESSA_PLACE, ALESSA);
            sc(w).move_arsia = true;
            sc(w).move_daria = true;
            sc(w).move_sibyl = true;
            light(w, 0.7);
            w.harry.anim.visible = false;
            next(w);
            before(w).trail_on = false;
        }
        1 => {
            animate(w, Walker::Character(CYBIL), 21);
            animate(w, Walker::Character(DAHLIA), 5);
            animate(w, Walker::Character(ALESSA_PLACE), 10);
            next(w);
        }
        2 | 3 => {
            if st == 2 {
                events::animate(w, AnimCommand::Lock, Walker::Character(CYBIL), 0, false);
                next(w);
            }
            fade(w, FADE_AUTO, false, 0);
        }
        4 | 5 => {
            if st == 4 {
                events::animate(w, AnimCommand::Unlock, Walker::Character(CYBIL), 0, false);
                next(w);
            }
            say(w, s, 15, &CYBIL_PART_VOICES);
            advance(w, 10.0, 0, 16, true, false);
        }
        6 | 7 => {
            if st == 6 {
                next(w);
            }
            say(w, s, 21, &CYBIL_PART_VOICES);
            advance(w, 10.0, 17, 31, true, false);
        }
        8 => advance(w, 10.0, 17, 31, true, true),
        9 | 10 => {
            if st == 9 {
                animate(w, Walker::Character(CYBIL), 22);
                next(w);
            }
            advance(w, 10.0, 32, 37, false, true);
        }
        11 | 12 => {
            if st == 11 {
                clear_story_flag(w, CUTSCENE_RUNNING);
                next(w);
                let (from, to) = (place_of(w, DAHLIA), place_of(w, CYBIL));
                heat::start_blast(w, from, to);
            }
            say(w, s, 22, &CYBIL_PART_VOICES);
            advance(w, 10.0, 32, 59, true, false);
            heat::update_blast(w);
        }
        13 | 14 => {
            if st == 13 {
                animate(w, Walker::Character(CYBIL), 23);
                next(w);
            }
            advance(w, 10.0, 32, 59, true, false);
            heat::update_blast(w);
            events::wait(w, q12(1.0), false);
        }
        15 | 16 => {
            if st == 15 {
                animate(w, Walker::Character(CYBIL), 24);
                say(w, s, 23, &CYBIL_PART_VOICES);
                light(w, 0.6);
                before(w).trail_on = true;
                next(w);
            }
            advance(w, 10.0, 61, 91, true, true);
        }
        17 => fade(w, FADE_AUTO, true, 0),
        _ => {
            first_step(w);
            sc(w).scene_step += 1;
            w.harry.anim.visible = true;
            remove_character(w, CYBIL);
            sc(w).move_sibyl = false;
        }
    }
}

// ---- Kaufmann's part -------------------------------------------------------------------------------------------------

/// The vial found, after Dahlia's part (the boss's track, 0 to 730). Dahlia turns (her sound, the music), the ending's
/// Kaufmann comes in (place 3) and their lines (51 to 66, Dahlia's and Kaufmann's animations played to their ends); then
/// the Incubator again and the bin turning, the fight's song, the bloody Incubator (place 5) taking its place with its
/// streamed line, the vial's burst at the bin (the beams' scene 9); Dahlia again (68 to 71), the little Incubus (place 0)
/// bleeding at its middle while the bloody Incubator fades; then the Incubus (place 2) set up, Dahlia's last track, the
/// beams' scene 10 and the glows on Dahlia's bones (drawn from step 62); the fade out. At the end Kaufmann and Dahlia
/// removed.
fn kaufmann_and_the_vial(w: &mut World, s: &mut Services<'_>) {
    let st = step(w);
    'steps: {
        match st {
            0 | 1 => {
                if st == 0 {
                    if w.files.length() != 0 {
                        break 'steps;
                    }
                    sc(w).voice_line = 0;
                    sc(w).track = LAST3;
                    sc(w).time = 0;
                    load_ending_character(w, s, ENDING_KAUFMANN, 2);
                    animate(w, Walker::Harry, 51);
                    animate(w, Walker::Character(DAHLIA), 19);
                    let at = place_of(w, DAHLIA);
                    requests::play_at(w, s, DAHLIA_ENTRANCE, at, DAHLIA_ENTRANCE_LOUDNESS, 0);
                    light(w, 0.7);
                    set_visible(w, DAHLIA, true);
                    for f in [FLAG_591, FLAG_592, FLAG_593, FLAG_575] {
                        clear_story_flag(w, f);
                    }
                    set_story_flag(w, CUTSCENE_RUNNING);
                    sc(w).move_daria = true;
                    next(w);
                }
                requests::crossfade_to(w, s, KAUFMANN_MUSIC);
            }
            2 => advance(w, 10.0, 0, 12, true, true),
            3 => advance(w, 10.0, 13, 37, true, true),
            4 => {
                if !finish_loads(w, s) {
                    break 'steps;
                }
                clear_character(w, KAUFMANN, ENDING_KAUFMANN);
                sc(w).move_kau = true;
                next(w);
            }
            5 | 6 => {
                if st == 5 {
                    animate(w, Walker::Character(KAUFMANN), 25);
                    next(w);
                }
                advance(w, 10.0, 38, 51, true, true);
            }
            7 => advance(w, 10.0, 52, 58, true, true),
            8 | 9 => {
                if st == 8 {
                    sc(w).time = q12(59.0);
                    animate(w, Walker::Character(KAUFMANN), 24);
                    animate(w, Walker::Character(DAHLIA), 20);
                    set_story_flag(w, FLAG_591);
                    next(w);
                }
                say(w, s, 51, &KAUFMANN_VOICES);
            }
            10 => {
                events::play_to_end(w, Walker::Character(DAHLIA), 21);
                advance(w, 10.0, 60, 78, true, false);
            }
            11 | 12 => {
                if st == 11 {
                    animate(w, Walker::Character(DAHLIA), 22);
                    next(w);
                }
                say(w, s, 57, &KAUFMANN_VOICES);
                advance(w, 10.0, 60, 78, true, false);
            }
            13 => {
                events::play_to_end(w, Walker::Character(KAUFMANN), 18);
                advance(w, 10.0, 79, 100, true, true);
            }
            14 | 15 => {
                if st == 14 {
                    animate(w, Walker::Character(KAUFMANN), 19);
                    sc(w).time = q12(101.0);
                    next(w);
                }
                say(w, s, 61, &KAUFMANN_VOICES);
            }
            16 | 17 => {
                if st == 16 {
                    animate(w, Walker::Character(DAHLIA), 23);
                    light(w, 0.6);
                    clear_story_flag(w, FLAG_591);
                    next(w);
                }
                say(w, s, 66, &KAUFMANN_VOICES);
                advance(w, 10.0, 102, 116, true, false);
            }
            18 => advance(w, 10.0, 102, 116, true, true),
            19 | 20 => {
                if st == 19 {
                    remove_character(w, DAHLIA);
                    remove_character(w, BOSS_INCUBATOR);
                    sc(w).move_mar = false;
                    sc(w).move_daria = false;
                    load_ending_character(w, s, INCUBATOR, 3);
                    animate(w, Walker::Character(KAUFMANN), 20);
                    light(w, 0.7);
                    next(w);
                }
                advance(w, 10.0, 117, 156, true, true);
            }
            21 | 22 => {
                if st == 21 {
                    sc(w).move_bin = true;
                    sc(w).bin_turn = deg(-167.6);
                    clear_story_flag(w, CUTSCENE_RUNNING);
                    requests::play_new_song(w, s, FIGHT_MUSIC);
                    next(w);
                }
                advance(w, 10.0, 157, 193, true, true);
            }
            23 | 24 => {
                if st == 23 {
                    if !finish_loads(w, s) {
                        break 'steps;
                    }
                    clear_character(w, BOSS_INCUBATOR, INCUBATOR);
                    load_ending_character(w, s, BLOODY_INCUBATOR, 1);
                    next(w);
                }
                advance(w, 7.5, 194, 280, true, true);
            }
            25..=27 => {
                if st == 25 {
                    if !map::chunks_loaded(w, s) {
                        break 'steps;
                    }
                    next(w);
                }
                if st <= 26 {
                    if !finish_loads(w, s) {
                        break 'steps;
                    }
                    sc(w).move_mar = true;
                    clear_character(w, BLOODY, BLOODY_INCUBATOR);
                    set_visible(w, BLOODY, false);
                    animate(w, Walker::Character(BOSS_INCUBATOR), 2);
                    // Version 1 makes Alessa solid here, after the red liquid; the owner (Nov 15, 9:41 pm) keeps her
                    // white dress see-through for the whole last fight, as she is everywhere else in this room.
                    chars::set_see_through(w, BLOODY_INCUBATOR, true);
                    light(w, 0.6);
                    requests::seek_voice_line(w, INCUBATOR_LINE);
                    next(w);
                }
                advance(w, 10.0, 281, 313, false, true);
            }
            28..=31 => {
                if st <= 28 {
                    next(w);
                }
                if st <= 29 {
                    next(w);
                }
                if st <= 30 {
                    requests::request(w, s, INCUBATOR_LINE);
                    next(w);
                }
                advance(w, 10.0, 281, 320, true, false);
                if !requests::voice_line_playing(w) {
                    next(w);
                }
            }
            32..=34 => {
                if st == 32 {
                    // Waits here while no line streams (as the game does).
                    if !requests::voice_line_playing(w) {
                        advance(w, 10.0, 281, 320, true, false);
                        break 'steps;
                    }
                    next(w);
                }
                if st <= 33 {
                    let at = sc(w).bin_place;
                    heat::start_burst(w, at);
                    beams::set_scene(w, 9);
                    next(w);
                }
                sc(w).time = q12(321.0);
                events::wait(w, q12(1.0), false);
                sc(w).move_bin = false;
                heat::update_burst(w);
            }
            35 | 36 => {
                if st == 35 {
                    sc(w).move_mar = false;
                    remove_character(w, BOSS_INCUBATOR);
                    sc(w).move_bar = true;
                    set_visible(w, BLOODY, true);
                    animate(w, Walker::Character(BLOODY), 1);
                    next(w);
                }
                if sound::idle(w) {
                    load_ending_character(w, s, ENDING_DAHLIA, 3);
                    next(w);
                }
                heat::update_burst(w);
                advance(w, 10.0, 322, 391, true, false);
            }
            37 => {
                advance(w, 10.0, 322, 391, true, true);
                if step(w) != 37 {
                    animate(w, Walker::Harry, 51);
                }
            }
            38 => {
                if map::chunks_loaded(w, s) {
                    next(w);
                }
                light(w, 0.7);
                sc(w).time = q12(392.0);
            }
            39 => {
                say(w, s, 68, &KAUFMANN_VOICES);
                set_story_flag(w, FLAG_591);
            }
            40 => {
                if !finish_loads(w, s) {
                    break 'steps;
                }
                clear_character(w, DAHLIA, ENDING_DAHLIA);
                next(w);
            }
            41 | 42 => {
                if st == 41 {
                    sc(w).move_daria = true;
                    animate(w, Walker::Character(DAHLIA), 22);
                    light(w, 0.6);
                    sc(w).time = q12(393.0);
                    next(w);
                }
                say(w, s, 70, &KAUFMANN_VOICES);
            }
            43 | 44 => {
                if st == 43 {
                    animate(w, Walker::Character(KAUFMANN), 22);
                    light(w, 0.7);
                    sc(w).move_daria = false;
                    remove_character(w, DAHLIA);
                    next(w);
                }
                say(w, s, 71, &KAUFMANN_VOICES);
                advance(w, 10.0, 394, 417, true, false);
            }
            45 | 46 => {
                if st == 45 {
                    load_ending_character(w, s, LITTLE_INCUBUS, 3);
                    next(w);
                }
                advance(w, 10.0, 394, 417, true, true);
            }
            47 => {
                if map::chunks_loaded(w, s) {
                    next(w);
                }
            }
            48 | 49 => {
                if st == 48 {
                    if !finish_loads(w, s) {
                        break 'steps;
                    }
                    clear_character(w, LITTLE, LITTLE_INCUBUS);
                    sc(w).move_litl = true;
                    chars::set_see_through(w, BLOODY_INCUBATOR, true);
                    set_story_flag(w, CUTSCENE_RUNNING);
                    light(w, 0.5);
                    next(w);
                }
                advance(w, 10.0, 418, 498, true, true);
                // The bloody Incubator fading (a sixteenth a second); every 0.2 to 0.3 s blood from the little one's middle.
                let dt = w.clock.delta_time;
                w.states.play_step_data[0] = w.states.play_step_data[0].wrapping_add(dt);
                if let Some(c) = w.chars.list.get_mut(BLOODY) {
                    c.fade = c.fade.wrapping_add(maths::mul_fixed(dt, 256) as i16);
                }
                if w.states.play_step_data[0] > q12(0.3) {
                    let random = w.random.next_15_bits();
                    let at = place_of(w, LITTLE);
                    let place = [at[0].wrapping_add(q12(0.2)), at[1].wrapping_add(q12(-0.9)), at[2].wrapping_add(q12(0.2))];
                    let since = &mut w.states.play_step_data[0];
                    *since = since.wrapping_sub(q12(0.2));
                    *since = since.wrapping_sub(random % q12(0.1));
                    blood::spill(w, Who::Character(LITTLE), place, 8, 1);
                }
            }
            50 | 51 => {
                if st == 50 {
                    remove_character(w, BLOODY);
                    remove_character(w, LITTLE);
                    sc(w).move_litl = false;
                    sc(w).move_bar = false;
                    load_ending_character(w, s, INCUBUS, 1);
                    before(w).boss_model = 1;
                    animate(w, Walker::Harry, 171);
                    animate(w, Walker::Character(KAUFMANN), 24);
                    blood::clear(w);
                    light(w, 0.7);
                    next(w);
                }
                advance(w, 10.0, 499, 509, true, true);
            }
            52 => {
                if !finish_loads(w, s) {
                    break 'steps;
                }
                clear_character(w, BOSS, INCUBUS);
                before(w).boss_model = 2;
                sc(w).move_bos = true;
                next(w);
            }
            53 | 54 => {
                if st == 53 {
                    chars::incubus::appear(w, BOSS);
                    load_ending_character(w, s, ENDING_DAHLIA, 3);
                    light(w, 0.8);
                    next(w);
                }
                advance(w, 10.0, 510, 539, true, true);
            }
            55 => {
                if !finish_loads(w, s) {
                    break 'steps;
                }
                clear_character(w, DAHLIA, ENDING_DAHLIA);
                sc(w).move_daria = true;
                next(w);
            }
            56 | 57 => {
                if st == 56 {
                    animate(w, Walker::Harry, 51);
                    animate(w, Walker::Character(DAHLIA), 28);
                    light(w, 0.9);
                    next(w);
                }
                advance(w, 10.0, 540, 586, true, true);
            }
            58 => {
                advance(w, 10.0, 587, 615, false, true);
                light(w, 0.8);
            }
            59 | 60 => {
                if st == 59 {
                    beams::set_scene(w, 10);
                    ending::clear_bone_glows(w);
                    ending::start_bone_glows(w);
                    next(w);
                }
                advance(w, 10.0, 587, 629, false, true);
            }
            61 | 62 => {
                if st == 61 {
                    animate(w, Walker::Character(DAHLIA), 24);
                    next(w);
                }
                advance(w, 10.0, 587, 730, true, true);
            }
            63 => fade(w, FADE_AUTO, true, 0),
            _ => {
                first_step(w);
                sc(w).scene_step += 1;
                remove_character(w, KAUFMANN);
                remove_character(w, DAHLIA);
                sc(w).move_kau = false;
                sc(w).move_daria = false;
            }
        }
    }
    if (62..64).contains(&step(w)) {
        ending::draw_bone_glows(w, ENDING_DAHLIA);
    }
}
