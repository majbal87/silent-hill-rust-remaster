// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Nowhere's second part's cutscenes: Lisa and Bloody Lisa (the same scenes as in map7_s01, with this place's messages),
//! Lisa's videotape, the ghost child Alessa in the corridor, the refrigerator opened (the Bloodsucker's scene when the
//! chain is broken, the refrigerator shaking when it was fixed), the steel plate unscrewed, the hidden room (Dahlia,
//! Kaufmann and the ghost doctors) and the hallway (Alessa and Dahlia).
//!
//! Facts: Version 2's maps/map7_s02/scenes.rs and Version 1's (their maths, branches, order and values), the place's file
//! on the player's disc (the tracks' names, the voice commands, the sounds' places), the disc's DMS files.
//!
//! Left out, who decided it: the disc read in the original's frames (ours read through the load queue, waited for as
//! the game's own wait inside the step); the screen drawn into the console's memory and read back for the hidden room's
//! picture and the Bloodsucker's trail, which are a frame operation of our renderer: the trail is the game's one trail
//! (`effects::draw_trail`, without map7_s00's rectangles, asked step by step: Version 1's map7_s03 draw_trail, never its
//! motion blur), the hidden room's kept picture (the people dissolving into the empty bed) is the game's kept picture
//! (`effects::keep_picture`, `effects::lay_kept_picture`: the step's picture kept, then laid over the later ones at
//! the picture's light, with the trail).

use engine::Services;

use super::{
    AfterLoads, CANCEL, HALLWAY_SEEN, HIDDEN_ROOM_SEEN, REFRIGERATOR_OPEN, REFRIGERATOR_SHAKEN, back_to_auto, deg, draw_picture,
    fade_borders, fade_picture, next_step, picture, pressed, q12, set_step, skip_pressed, st, step, warp_camera,
};
use crate::anim::cutscene;
use crate::environment::Attachment;
use crate::events::{
    self, AnimCommand, BORDERS_SHOWN, FADE_AUTO, FADE_START, ItemCommand, PictureCommand, Walker, set_story_flag,
};
use crate::maps;
use crate::maths::{self, Vector};
use crate::play::SESSION_CUTSCENE;
use crate::records::anims::Cutscene;
use crate::sound::requests;
use crate::{PlayState, World, chars, fade, harry, map};

// ---- The scenes' values ---------------------------------------------------------------------------------------------

/// The voice commands of the messages with audio: Lisa's scene, the videotape, the hidden room, the hallway.
const LISA_VOICES: [u16; 12] = [4690, 4677, 4686, 4670, 4669, 4685, 4679, 4689, 4672, 4673, 4682, 4671];
const TAPE_VOICES: [u16; 2] = [4660, 0];
const HIDDEN_ROOM_VOICES: [u16; 15] =
    [4712, 4794, 4728, 4751, 4733, 4767, 4778, 4739, 4718, 4721, 4719, 4769, 4765, 4714, 4774];
const HALLWAY_VOICES: [u16; 14] = [4768, 4776, 4777, 4701, 4788, 4713, 4745, 4742, 4703, 4809, 4720, 4704, 4732, 4806];

/// The DMS tracks of Harry, Lisa, the light and its target, Bloody Lisa, the door, Dahlia (in the hidden room), Kaufmann,
/// the two ghost doctors, Alessa, Dahlia (in the hallway).
const HERO: &[u8] = b"HERO";
const LISA_TRACK: &[u8] = b"LISA";
const LIGHT: &[u8] = b"LIGHT";
const LIGHT_TARGET: &[u8] = b"L_INT";
const BLOODY_LISA_TRACK: &[u8] = b"BLS";
const DOOR_TRACK: &[u8] = b"ADOOR";
const DARIA_TRACK: &[u8] = b"DARIA";
const KAUFMANN_TRACK: &[u8] = b"KAU";
const DOCTOR_1_TRACK: &[u8] = b"DOC1";
const DOCTOR_2_TRACK: &[u8] = b"DOC2";
const ALESSA_TRACK: &[u8] = b"ALESSA";
const DAHLIA_TRACK: &[u8] = b"DAHLIA";

/// The tracks' records.
const NURSE1: &str = "cutscenes/NURSE1";
const NURSE2: &str = "cutscenes/NURSE2";
const KITCHEN1: &str = "cutscenes/KITCHEN1";
const HIDDEN1: &str = "cutscenes/HIDDEN1";
const HALLWAY: &str = "cutscenes/HALLWAY";
const DRIVR: &str = "cutscenes/DRIVR";

/// Harry's animations for Lisa's cutscene (file 57); the videotape's picture.
const HARRY_LISA_ANIMATIONS: i32 = 57;
const VIDEOTAPE_PICTURE: i32 = 1882;

/// Characters.
const BLOODSUCKER: i32 = 21;
const DAHLIA: i32 = 30;
const LISA: i32 = 32;
const BLOODY_LISA: i32 = 33;
const GHOST_CHILD_ALESSA: i32 = 35;
const KAUFMANN: i32 = 38;
const GHOST_DOCTOR: i32 = 42;

/// Story flags: Lisa's first cutscene over (482), her second over (484), the ghost child seen (548), Lisa turned (570) and
/// her cutscene skipped (571), the refrigerator's scene seen (573).
const LISA_SCENE_OVER: i32 = 482;
const BLOODY_LISA_OVER: i32 = 484;
const GHOST_CHILD_SEEN: i32 = 548;
const LISA_TURNED: i32 = 570;
const LISA_SCENE_SKIPPED: i32 = 571;
const REFRIGERATOR_SCENE: i32 = 573;

/// The videotape.
const VIDEOTAPE: u8 = 110;

/// Sounds and voices: the door slammed and hit, the videotape, the refrigerator rattling and opening, the Bloodsucker, the
/// plate falling, the screwdriver turning; Lisa's voice, another voice, Alessa's, the Bloodsucker's scene; the end of a
/// cutscene's sounds.
const DOOR_SLAM: i32 = 1336;
const DOOR_HIT: i32 = 1337;
const TAPE_SOUND: i32 = 1526;
const RATTLE: i32 = 1666;
const REFRIGERATOR_OPENS: i32 = 1667;
const BLOODSUCKER_SOUND: i32 = 1668;
const PLATE_FALLS: i32 = 1655;
const SCREW_TURN: i32 = 1656;
const LISA_VOICE: i32 = 4664;
const XA_4662: i32 = 4662;
const ALESSA_VOICE: i32 = 4699;
const BLOODSUCKER_VOICE: i32 = 4731;
const CUTSCENE_SOUNDS_END: i32 = 19;
/// Half loudness, no flags.
const HALF: i32 = 128;
const NO_FLAGS: i32 = 0;

/// Music: track 4.
const TRACK_4: i32 = 4;

/// Where sounds play: the videotape; the refrigerator; the screwdriver and the plate falling.
const TAPE_PLACE: Vector = [398950, -2048, -241664];
const REFRIGERATOR_PLACE: Vector = [86425, -6144, -248832];
const SCREW_PLACE: Vector = [-258867, -5939, -569548];
const PLATE_PLACE: Vector = [-257638, 0, -569753];

/// The objects the hidden room draws by name (named as the map is entered): the bed (drawn as its picture fades) and its
/// cover (never drawn by the room itself).
pub(super) const BED: (&str, Vector, [i16; 3]) = ("BED3_HID", [q12(139.6), 0, q12(-59.6)], [0, deg(90.0), 0]);
pub(super) const COVER: (&str, Vector) = ("COVER_HI", [q12(139.71), q12(0.3), q12(-59.55)]);

// ---- Small helpers --------------------------------------------------------------------------------------------------

/// Sets who's animation state.
fn animate(w: &mut World, who: Walker, state: i32) {
    events::animate(w, AnimCommand::SetState, who, state, false);
}

/// A message of the scene with its voice line.
fn say(w: &mut World, s: &mut Services<'_>, message: i32, voices: &[u16]) {
    let line = st(w).timeline.voice_line;
    let after = events::show_spoken_message(w, s, message, voices, line);
    st(w).timeline.voice_line = after;
}

/// The cutscene's timeline moved on at `rate` keyframes a second from `start` to `end`.
fn advance_at(w: &mut World, rate: f32, start: i32, end: i32, stop_at_end: bool, then_next: bool) {
    let time = st(w).timeline.time;
    let time = events::advance_cutscene_timer(w, time, q12(rate), q12(start as f32), q12(end as f32), stop_at_end, then_next);
    st(w).timeline.time = time;
}

/// The same at 10 keyframes a second.
fn advance(w: &mut World, start: i32, end: i32, stop_at_end: bool, then_next: bool) {
    advance_at(w, 10.0, start, end, stop_at_end, then_next);
}

/// Track `name` asked for.
fn read_track(w: &mut World, s: &mut Services<'_>, name: &str) {
    let asked = w.files.request_record::<Cutscene>(s.loads, name);
    st(w).timeline.read = Some(asked);
}

/// The track asked for taken once in.
fn take_track(w: &mut World, s: &mut Services<'_>) {
    if let Some(asked) = st(w).timeline.read.take() {
        let track = s.loads.take::<Cutscene>(asked.load);
        st(w).timeline.track = track;
    }
}

/// An event's step's wait for the file queue inside its tick; true once over (the game's own wait over its frames).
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

/// The event's wait entered: true if it's over already, false to resume in later frames.
pub(super) fn begin_wait(w: &mut World, s: &mut Services<'_>, wait: AfterLoads) -> bool {
    st(w).loads_wait = Some(wait);
    if after_loads(w, s) {
        st(w).loads_wait = None;
        true
    } else {
        false
    }
}

/// The tick resumed in an event's wait for the file queue: the wait, then the rest of the event's step and of its
/// function. True once the event's function has ended.
pub fn resume_after_loads(w: &mut World, s: &mut Services<'_>) -> bool {
    if !after_loads(w, s) {
        return false;
    }
    match st(w).loads_wait.take() {
        Some(AfterLoads::LisaReads) => {
            lisa_reads_in(w, s);
            requests::crossfade_to(w, s, TRACK_4);
            lisa_rest(w, s);
        }
        Some(AfterLoads::LisaModel) => {
            lisa_model_in(w);
            lisa_rest_after_model(w, s);
        }
        Some(AfterLoads::BloodyLisaRead) => {
            bloody_lisa_read_in(w, s);
            bloody_lisa_rest(w);
        }
        Some(AfterLoads::BloodyLisaEnd) => {
            bloody_lisa_end(w, s);
            bloody_lisa_rest(w);
        }
        Some(AfterLoads::GhostChildModel) => {
            ghost_child_model_in(w);
        }
        Some(AfterLoads::BloodsuckerModel) => {
            bloodsucker_model_in(w, s);
            bloodsucker_rest(w, s);
        }
        Some(AfterLoads::HiddenRead) => {
            hidden_read_in(w, s);
            if !begin_wait(w, s, AfterLoads::HiddenModels) {
                return false;
            }
            hidden_models_in(w, s);
            hidden_rest(w, s);
        }
        Some(AfterLoads::HiddenModels) => {
            hidden_models_in(w, s);
            hidden_rest(w, s);
        }
        Some(AfterLoads::HallwayRead) => {
            hallway_read_in(w, s);
            if !begin_wait(w, s, AfterLoads::HallwayModels) {
                return false;
            }
            hallway_models_in(w, s);
            hallway_rest(w, s);
        }
        Some(AfterLoads::HallwayModels) => {
            hallway_models_in(w, s);
            hallway_rest(w, s);
        }
        Some(AfterLoads::ScrewdriverRead) => {
            screwdriver_read_in(w, s);
            advance(w, 0, 31, false, true);
            screw_sound(w, s);
            unscrew_rest(w, s);
        }
        Some(AfterLoads::SquareDoorPicture) => super::square_door_picture_in(w, s),
        None => {}
    }
    true
}

/// Where track character `name` is at `time` (zeros where the track has none, as the game takes them).
fn on_track(w: &mut World, name: &[u8], time: i32) -> (Vector, [i16; 3]) {
    st(w).timeline.track.as_ref().and_then(|t| cutscene::character(t, name, time)).unwrap_or_default()
}

/// Harry placed along the track at `time`.
fn place_harry(w: &mut World, time: i32) {
    let (position, rotation) = on_track(w, HERO, time);
    w.harry.position = position;
    w.harry.rotation = rotation;
}

/// The character in place `who` along track `name` at the running time.
fn along_track(w: &mut World, who: usize, name: &[u8]) {
    let time = st(w).timeline.time;
    let (position, rotation) = on_track(w, name, time);
    if let Some(c) = w.chars.list.get_mut(who) {
        c.position = position;
        c.rotation = rotation;
    }
}

/// The camera along the track at `time`, warped there.
fn camera_along_track(w: &mut World, time: i32) {
    let Some((at, along)) = st(w).timeline.track.as_ref().map(|t| (cutscene::camera_at(t, time), crate::camera::Along::track(t, time))) else {
        return;
    };
    w.camera.set_projection(at.projection as i16);
    w.camera.move_along(at.position, None, along);
    w.camera.look_along(at.look_at, None, along);
}

/// The light moved along its track and turned toward its target's (the bone-less, world-placed light of a scene). The
/// original's angle of the light's own track is read and not used.
fn light_along_track(w: &mut World) {
    let time = st(w).timeline.time;
    let (at, _) = on_track(w, LIGHT, time);
    let (target, _) = on_track(w, LIGHT_TARGET, time);
    let dy = target[1].wrapping_sub(at[1]);
    let dx = target[0].wrapping_sub(at[0]);
    let dz = target[2].wrapping_sub(at[2]);
    let level = maps::distance_q6(dx, dz);
    let attachment = &mut w.environment.attachment;
    attachment.place = at;
    attachment.bone = None;
    attachment.turn_bone = None;
    attachment.angles = [maths::atan2(dy, level).wrapping_neg() as i16, maths::atan2(dx, dz) as i16, 0];
}

/// The flashlight on (kept in the save's toggles).
fn flashlight_on(w: &mut World) {
    let World { environment, save, .. } = w;
    environment.flashlight_on(&mut save.item_toggles);
}

/// The light at `strength` (fixed in the world: the game's bones cleared, so the track places it).
fn light_in_world(w: &mut World, strength: f32) {
    let a = &mut w.environment.attachment;
    a.bone = None;
    a.turn_bone = None;
    a.strength = q12(strength) as i16;
}

/// The light back on Harry's chest at full strength.
fn light_on_chest(w: &mut World) {
    w.environment.attachment = Attachment::on_chest();
}

/// Where Harry's animation is on the timeline from its first keyframe (Q12 keyframes).
fn harry_animation_time(w: &World) -> i32 {
    let first = harry::anim_info(&w.harry, w.harry.anim.status).map_or(0, |i| i.start_keyframe as i32);
    w.harry.anim.time.wrapping_sub(first << 12)
}

/// Harry shown or hidden.
fn show_harry(w: &mut World, visible: bool) {
    w.harry.anim.visible = visible;
}

/// Harry's item in hand shown or hidden.
fn show_held(w: &mut World, shown: bool) {
    crate::items::held::show(w, shown);
}

/// The session's cutscene switch on.
fn cutscene_on(w: &mut World) {
    w.play.session_flags |= SESSION_CUTSCENE;
}

// ---- Lisa -----------------------------------------------------------------------------------------------------------

/// Lisa in the nurses' room: Harry's animations for it and the DMS read while the borders show and the light dims, Lisa's
/// model read and she is placed; "Harry?", "Lisa... What's the matter with you?", "Lisa?", "Save me from them.", her voice
/// as she turns, Bloody Lisa's model reading as the picture fades; Harry put at the room's door. The skip button jumps to
/// a quick fade from step 4 to 20. While the timeline runs it places Harry, Lisa and the camera.
pub fn lisa_scene(w: &mut World, s: &mut Services<'_>) {
    if (4..=20).contains(&step(w)) && skip_pressed(w) {
        set_step(w, 22);
    }
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                st(w).timeline.voice_line = 0;
                harry::read_keyframes_over_map_set(w, s, HARRY_LISA_ANIMATIONS);
                read_track(w, s, NURSE1);
                if !begin_wait(w, s, AfterLoads::LisaReads) {
                    return;
                }
                lisa_reads_in(w, s);
            }
            requests::crossfade_to(w, s, TRACK_4);
        }
        2 => fade_picture(w, FADE_AUTO, false, q12(1.0)),
        3 | 4 => {
            if s0 == 3 {
                if !begin_wait(w, s, AfterLoads::LisaModel) {
                    return;
                }
                lisa_model_in(w);
            }
            lisa_rest_after_model_tick(w, s);
        }
        5 | 6 => {
            if s0 == 5 {
                animate(w, Walker::Harry, 72);
                next_step(w);
            }
            say(w, s, 111, &LISA_VOICES);
            advance(w, 0, 20, true, false);
        }
        7 => advance(w, 0, 20, true, true),
        8 | 9 => {
            if s0 == 8 {
                animate(w, Walker::Character(0), 5);
                animate(w, Walker::Harry, 51);
                st(w).timeline.time = q12(21.0);
                next_step(w);
            }
            say(w, s, 112, &LISA_VOICES);
        }
        10 => say(w, s, 118, &LISA_VOICES),
        11 | 12 => {
            if s0 == 11 {
                animate(w, Walker::Character(0), 17);
                next_step(w);
            }
            say(w, s, 121, &LISA_VOICES);
            advance(w, 22, 97, false, false);
        }
        13 | 14 => {
            if s0 == 13 {
                next_step(w);
            }
            advance(w, 22, 97, false, true);
        }
        15 | 16 => {
            if s0 == 15 {
                animate(w, Walker::Harry, 155);
                requests::request(w, s, LISA_VOICE);
                next_step(w);
            }
            advance(w, 22, 132, true, true);
        }
        17 | 18 => {
            if s0 == 17 {
                animate(w, Walker::Character(0), 18);
                set_story_flag(w, LISA_TURNED);
                next_step(w);
            }
            advance(w, 133, 157, true, true);
        }
        19 | 20 => {
            if s0 == 19 {
                chars::load_model(w, s, BLOODY_LISA);
                put_harry_at_door(w, s);
                next_step(w);
            }
            fade_picture(w, FADE_AUTO, true, q12(0.5));
        }
        21 => crate::end_play_steps(w),
        22 => fade_picture(w, FADE_AUTO, true, 0),
        _ => {
            if s0 == 23 {
                set_story_flag(w, LISA_SCENE_SKIPPED);
                next_step(w);
            }
            if s0 == 23 || s0 == 24 {
                put_harry_at_door(w, s);
                chars::load_model(w, s, BLOODY_LISA);
                next_step(w);
            }
            crate::set_play_state(w, PlayState::Gameplay);
            set_story_flag(w, LISA_SCENE_OVER);
            chars::despawn(w, 0);
            requests::request(w, s, CUTSCENE_SOUNDS_END);
        }
    }
    lisa_rest(w, s);
}

/// The scene's first step's load done: the track ready, Lisa's model asked (every other's freed), the borders and the
/// dimmed flashlight, Harry's first animation and empty hand, the song.
fn lisa_reads_in(w: &mut World, s: &mut Services<'_>) {
    take_track(w, s);
    st(w).timeline.time = 0;
    chars::free_models(w, s);
    chars::load_model(w, s, LISA);
    fade::fade_in_default_speed(w);
    w.events.borders.step = BORDERS_SHOWN;
    w.environment.attachment.strength = q12(0.8) as i16;
    cutscene_on(w);
    flashlight_on(w);
    animate(w, Walker::Harry, 51);
    harry::empty_hand(w);
    show_held(w, false);
    requests::change_song(w, TRACK_4);
    next_step(w);
}

/// Lisa's model in: she spawns, the next step.
fn lisa_model_in(w: &mut World) {
    chars::spawn(w, LISA, 0, q12(130.0), q12(-70.0), deg(0.0), 3);
    next_step(w);
}

/// The rest of step 3's tick after her model is in: the first line along the timeline.
fn lisa_rest_after_model(w: &mut World, s: &mut Services<'_>) {
    lisa_rest_after_model_tick(w, s);
    lisa_rest(w, s);
}

fn lisa_rest_after_model_tick(w: &mut World, s: &mut Services<'_>) {
    say(w, s, 111, &LISA_VOICES);
    advance(w, 0, 20, true, false);
    events::wait(w, q12(0.8), false);
}

/// The rest of the tick: while the timeline runs Harry, Lisa and the camera along it.
fn lisa_rest(w: &mut World, _s: &mut Services<'_>) {
    let time = st(w).timeline.time;
    if time >= 0 {
        place_harry(w, time);
        along_track(w, 0, LISA_TRACK);
        camera_along_track(w, time);
    }
}

/// Harry at the nurses' room's door, the chunks around him chosen again.
fn put_harry_at_door(w: &mut World, s: &mut Services<'_>) {
    w.harry.position[0] = q12(180.0);
    w.harry.position[2] = q12(-100.0);
    map::choose_chunks(w, s);
}

/// Bloody Lisa: her DMS and she is placed by Harry; she comes at him along the timeline, the light following its track
/// while the flashlight is off, the door slamming (then following its own track) and hit, a voice, the fade out once the
/// voice has ended. The skip button jumps to a quick fade from step 2 to 15. At the end Harry's map animations again, his
/// weapon and light back.
pub fn bloody_lisa(w: &mut World, s: &mut Services<'_>) {
    if (2..=15).contains(&step(w)) && skip_pressed(w) {
        set_step(w, 17);
    }
    let s0 = step(w);
    'steps: {
        match s0 {
            0 => {
                read_track(w, s, NURSE2);
                if !begin_wait(w, s, AfterLoads::BloodyLisaRead) {
                    return;
                }
                bloody_lisa_read_in(w, s);
            }
            1 | 2 => {
                if s0 == 1 {
                    animate(w, Walker::Harry, 156);
                    animate(w, Walker::Character(0), 6);
                    fade_picture(w, FADE_START, false, 0);
                    next_step(w);
                }
                advance(w, 0, 43, true, true);
            }
            3 => advance(w, 44, 59, true, true),
            4 | 5 => {
                if s0 == 4 {
                    animate(w, Walker::Harry, 157);
                    light_in_world(w, 1.0);
                    w.environment.flare_off = true;
                    next_step(w);
                }
                advance(w, 60, 76, true, true);
                light_along_track(w);
            }
            6 | 7 => {
                if s0 == 6 {
                    st(w).door_on_track = true;
                    w.environment.flare_off = false;
                    light_on_chest(w);
                    w.environment.attachment.strength = q12(0.8) as i16;
                    let door = st(w).door_at;
                    requests::play_at(w, s, DOOR_SLAM, door, HALF, NO_FLAGS);
                    next_step(w);
                }
                advance(w, 77, 100, true, true);
            }
            8 | 9 => {
                if s0 == 8 {
                    animate(w, Walker::Harry, 158);
                    chars::despawn(w, 0);
                    let door = st(w).door_at;
                    requests::play_at(w, s, DOOR_HIT, door, HALF, NO_FLAGS);
                    next_step(w);
                }
                advance(w, 101, 152, true, false);
                events::wait(w, q12(0.3), false);
            }
            10 | 11 => {
                if s0 == 10 {
                    requests::request(w, s, XA_4662);
                    next_step(w);
                }
                advance(w, 101, 142, false, true);
            }
            12 | 13 => {
                if s0 == 12 {
                    next_step(w);
                }
                advance(w, 101, 152, true, false);
                fade_picture(w, FADE_AUTO, true, q12(0.25));
            }
            14 | 15 => {
                if s0 == 14 {
                    if !requests::idle(w) {
                        break 'steps;
                    }
                    next_step(w);
                }
                events::wait(w, q12(2.0), false);
            }
            16 => set_step(w, 19),
            17 => fade_picture(w, FADE_AUTO, true, 0),
            18 => {
                requests::request(w, s, CUTSCENE_SOUNDS_END);
                chars::despawn(w, 0);
                next_step(w);
            }
            _ => {
                if s0 == 19 {
                    let map = w.save.map;
                    harry::read_map_keyframes(w, s, map);
                    if !begin_wait(w, s, AfterLoads::BloodyLisaEnd) {
                        return;
                    }
                    next_step(w);
                }
                bloody_lisa_finish(w, s);
            }
        }
    }
    bloody_lisa_rest(w);
}

/// The track in: Bloody Lisa placed by Harry, the timeline at 0.
fn bloody_lisa_read_in(w: &mut World, s: &mut Services<'_>) {
    take_track(w, s);
    let [x, _, z] = w.harry.position;
    chars::spawn(w, BLOODY_LISA, 0, x, z.wrapping_add(q12(1.0)), 0, 3);
    let state = st(w);
    state.timeline.time = 0;
    state.timeline.voice_line = 0;
    state.door_on_track = false;
    next_step(w);
}

/// The last step's wait over: the scene's end.
fn bloody_lisa_end(w: &mut World, s: &mut Services<'_>) {
    next_step(w);
    bloody_lisa_finish(w, s);
}

/// Harry's control back, the light and the weapon restored.
fn bloody_lisa_finish(w: &mut World, s: &mut Services<'_>) {
    harry::unfreeze(w, s, 0);
    crate::set_play_state(w, PlayState::Gameplay);
    st(w).timeline.time = -1;
    back_to_auto(w, true);
    set_story_flag(w, BLOODY_LISA_OVER);
    fade_borders(w, FADE_START, false);
    w.environment.flare_off = false;
    light_on_chest(w);
    w.environment.attachment.strength = q12(1.0) as i16;
    flashlight_on(w);
    harry::restore_weapon(w);
    show_held(w, true);
    chars::free_models(w, s);
    fade_picture(w, FADE_START, false, q12(1.0));
}

/// While the timeline runs: Harry, Lisa, the door while it follows its track, the camera.
fn bloody_lisa_rest(w: &mut World) {
    let time = st(w).timeline.time;
    if time < 0 {
        return;
    }
    place_harry(w, time);
    along_track(w, 0, BLOODY_LISA_TRACK);
    if st(w).door_on_track {
        let (at, turn) = on_track(w, DOOR_TRACK, time);
        let state = st(w);
        state.door_at = at;
        state.door_turn = turn;
    }
    camera_along_track(w, time);
}

// ---- Lisa's videotape -----------------------------------------------------------------------------------------------

/// Lisa's videotape: Harry kneels by it (the camera beside him), its sound, its picture with its voice line (skip or
/// cancel ends it), he stands up with the sound again; the tape added to the inventory.
pub fn videotape(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                picture(w, s, PictureCommand::Read, VIDEOTAPE_PICTURE);
                st(w).timeline.voice_line = 0;
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 | 3 => {
            if s0 == 2 {
                animate(w, Walker::Harry, 146);
                events::screen_fade(w, FADE_START, true, events::FADE_SCREEN_BORDERS, 0, false);
                w.harry.position[0] = q12(97.61);
                w.harry.position[2] = q12(-59.59);
                w.harry.rotation[1] = q12(0.8915) as i16;
                warp_camera(w, [q12(100.56), q12(-1.06), q12(-61.53)], [q12(97.61), q12(-0.73), q12(-59.2)]);
                next_step(w);
            }
            events::wait(w, q12(2.5), false);
        }
        4 | 5 => {
            if s0 == 4 {
                requests::play_at(w, s, TAPE_SOUND, TAPE_PLACE, HALF, NO_FLAGS);
                next_step(w);
            }
            fade_picture(w, FADE_AUTO, true, 0);
        }
        6 => picture(w, s, PictureCommand::AwaitRead, 0),
        7 => {
            fade_picture(w, FADE_AUTO, false, 0);
            draw_picture(w, s);
        }
        8 => {
            say(w, s, 32, &TAPE_VOICES);
            draw_picture(w, s);
            if step(w) == 8 && (skip_pressed(w) || pressed(w, CANCEL)) {
                requests::request(w, s, CUTSCENE_SOUNDS_END);
                next_step(w);
            }
        }
        9 => {
            fade_picture(w, FADE_AUTO, true, 0);
            draw_picture(w, s);
        }
        10 => {
            animate(w, Walker::Harry, 147);
            next_step(w);
        }
        11 | 12 => {
            if s0 == 11 {
                events::animate(w, AnimCommand::Lock, Walker::Harry, 0, false);
                fade_picture(w, FADE_START, false, 0);
                next_step(w);
            }
            events::wait(w, q12(0.5), false);
        }
        13 | 14 => {
            if s0 == 13 {
                requests::play_at(w, s, TAPE_SOUND, TAPE_PLACE, HALF, NO_FLAGS);
                next_step(w);
            }
            events::unlock_and_play_to_end(w, Walker::Harry);
        }
        _ => {
            harry::unfreeze(w, s, 0);
            crate::set_play_state(w, PlayState::Gameplay);
            back_to_auto(w, false);
            fade_borders(w, FADE_START, false);
            events::item_command(w, s, ItemCommand::Add, VIDEOTAPE, 1, false);
        }
    }
}

// ---- The ghost child ------------------------------------------------------------------------------------------------

/// The ghost child Alessa in the corridor: Harry hidden, the camera looking along the corridor, then towards where she
/// appears; her voice, the camera turning after her twice; she fades away (a quarter a second) and the scene ends a second
/// later. The skip button jumps to the fade out from step 1 to 13.
pub fn ghost_child(w: &mut World, s: &mut Services<'_>) {
    if (1..=13).contains(&step(w)) && skip_pressed(w) {
        set_step(w, 14);
    }
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                chars::free_models(w, s);
                chars::load_model(w, s, GHOST_CHILD_ALESSA);
                w.events.borders.step = BORDERS_SHOWN;
                fade::fade_in_default_speed(w);
                show_harry(w, false);
                w.environment.flare_off = true;
                warp_camera(w, [q12(20.09), q12(-0.9), q12(-97.78)], [q12(18.5), q12(0.2), q12(-101.28)]);
                next_step(w);
            }
            fade_picture(w, FADE_AUTO, false, 0);
        }
        2 | 3 => {
            if s0 == 2 {
                reset_look_tweens(w);
                next_step(w);
            }
            events::wait(w, q12(0.8), false);
        }
        4 => {
            look_by_tweens(w, [-0.7901, -2.1299, 0.45], 3.0, [18.5, 0.2, -101.28], false);
            events::wait(w, q12(3.0), false);
        }
        5 => {
            reset_look_tweens(w);
            if !begin_wait(w, s, AfterLoads::GhostChildModel) {
                return;
            }
            ghost_child_model_in(w);
        }
        6 | 7 => {
            if s0 == 6 {
                animate(w, Walker::Character(0), 11);
                requests::request(w, s, ALESSA_VOICE);
                next_step(w);
            }
            events::wait(w, q12(0.5), false);
        }
        8 => {
            look_by_tweens(w, [3.74, 0.3902, -0.6602], 3.4, [17.71, -1.93, -100.83], false);
            events::wait(w, q12(3.4), false);
        }
        9 => {
            reset_look_tweens(w);
            next_step(w);
        }
        10 => events::wait(w, q12(0.5), false),
        11 => {
            look_by_tweens(w, [-0.1302, 1.21, -0.05], 0.6, [21.45, -1.54, -101.49], true);
            events::wait(w, q12(0.6), false);
        }
        12 => {
            let delta = w.clock.delta_time;
            if let Some(c) = w.chars.list.first_mut() {
                c.fade = c.fade.wrapping_add(maths::mul_fixed(q12(0.25), delta) as i16);
            }
            if w.chars.list.first().is_some_and(|c| c.fade as i32 > q12(1.0)) {
                chars::despawn(w, 0);
                next_step(w);
            }
        }
        13 => {
            events::wait(w, q12(1.0), false);
            if step(w) != 13 {
                crate::end_play_steps(w);
            }
        }
        14 => fade_picture(w, FADE_AUTO, true, 0),
        _ => {
            if s0 == 15 {
                chars::despawn(w, 0);
                requests::request(w, s, CUTSCENE_SOUNDS_END);
                fade_picture(w, FADE_START, false, 0);
                next_step(w);
            }
            harry::unfreeze(w, s, 0);
            crate::set_play_state(w, PlayState::Gameplay);
            back_to_auto(w, true);
            set_story_flag(w, GHOST_CHILD_SEEN);
            fade_borders(w, FADE_START, false);
            show_harry(w, true);
            w.environment.flare_off = false;
            chars::free_models(w, s);
        }
    }
}

/// Alessa's model in: she appears in the corridor.
fn ghost_child_model_in(w: &mut World) {
    chars::spawn(w, GHOST_CHILD_ALESSA, 0, q12(21.2), q12(-100.5), deg(180.0), 3);
    next_step(w);
}

/// The three tweens the camera's look target moves by (timers 3 to 5) from 0.
fn reset_look_tweens(w: &mut World) {
    for i in 3..=5 {
        events::reset_tween(w, i);
    }
}

/// The camera looking at `from` (m) moved by `by` (m) over `seconds` (timers 3 to 5), warped there when `warp`.
fn look_by_tweens(w: &mut World, by: [f32; 3], seconds: f32, from: [f32; 3], warp: bool) {
    let x = events::tween_linear(w, q12(by[0]), q12(seconds), 3).wrapping_add(q12(from[0]));
    let y = events::tween_linear(w, q12(by[1]), q12(seconds), 4).wrapping_add(q12(from[1]));
    let z = events::tween_linear(w, q12(by[2]), q12(seconds), 5).wrapping_add(q12(from[2]));
    if warp {
        // Warped every step, going along with the tweens (`Along`).
        events::look_camera_along(w, None, x, y, z, crate::camera::Along::Goes("the look's tweens"));
    } else {
        events::look_camera(w, None, x, y, z, 0, 0, 0, 0, false);
    }
}

// ---- The refrigerator -----------------------------------------------------------------------------------------------

/// The refrigerator opened with its chain broken: its sound, the DMS while Harry stops; the borders, the Bloodsucker's
/// model, Harry's animation (the timeline follows it, to keyframe 29); the Bloodsucker comes out, its sound, the
/// refrigerator's door halves thrown open, the picture trailing (to keyframe 39); its voice at keyframe 96, the fade out
/// and the game over. From step 6 the Bloodsucker's timer follows Harry's animation too.
pub fn bloodsucker_scene(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                requests::play_at(w, s, REFRIGERATOR_OPENS, REFRIGERATOR_PLACE, HALF, NO_FLAGS);
                read_track(w, s, KITCHEN1);
                set_story_flag(w, REFRIGERATOR_OPEN);
                st(w).timeline.time = -1;
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => {
            if map::chunks_loaded(w, s) {
                next_step(w);
            }
        }
        3 | 4 => {
            if s0 == 3 {
                take_track(w, s);
                w.events.borders.step = BORDERS_SHOWN;
                cutscene_on(w);
                chars::free_models(w, s);
                chars::load_model(w, s, BLOODSUCKER);
                animate(w, Walker::Harry, 144);
                st(w).timeline.time = 0;
                next_step(w);
            }
            if w.harry.anim.status & 1 != 0 {
                let time = harry_animation_time(w);
                st(w).timeline.time = time;
                if time > q12(29.0) {
                    st(w).timeline.time = q12(29.0);
                    next_step(w);
                }
            }
        }
        5 | 6 => {
            if s0 == 5 {
                if !begin_wait(w, s, AfterLoads::BloodsuckerModel) {
                    return;
                }
                bloodsucker_model_in(w, s);
            }
            let time = harry_animation_time(w);
            st(w).timeline.time = time;
            // The trail of the frame before (the picture last shown laid at half over the new one).
            crate::effects::draw_trail(w, 0);
            if time > q12(39.0) {
                st(w).timeline.time = q12(39.0);
                next_step(w);
            }
        }
        7 => {
            let time = harry_animation_time(w);
            st(w).timeline.time = time;
            if time > q12(96.0) {
                requests::request(w, s, BLOODSUCKER_VOICE);
                next_step(w);
            }
        }
        8 => {
            fade_picture(w, FADE_AUTO, true, q12(1.0));
            st(w).timeline.time = harry_animation_time(w);
        }
        9 => events::wait(w, q12(2.0), false),
        _ => {
            fade_borders(w, FADE_START, false);
            crate::set_play_state(w, PlayState::GameOver);
        }
    }
    bloodsucker_rest(w, s);
}

/// The Bloodsucker's model in: it comes out, its sound, the scene's flag, the door halves thrown open.
fn bloodsucker_model_in(w: &mut World, s: &mut Services<'_>) {
    chars::spawn(w, BLOODSUCKER, 64, q12(21.5), q12(-60.8), deg(-90.0), 17);
    requests::request(w, s, BLOODSUCKER_SOUND);
    set_story_flag(w, REFRIGERATOR_SCENE);
    let turns = [deg(25.0), deg(58.0), deg(-50.0), deg(-15.0)];
    st(w).door_half_turns = turns;
    next_step(w);
}

/// The tick's end: the Bloodsucker's timer follows Harry's animation from step 6, and while the timeline runs Harry and
/// the camera along it.
fn bloodsucker_rest(w: &mut World, _s: &mut Services<'_>) {
    if step(w) >= 6 {
        let time = harry_animation_time(w);
        if let Some(c) = w.chars.list.first_mut() {
            c.bloodsucker_mut().drink_time = time;
        }
    }
    let time = st(w).timeline.time;
    if time >= 0 {
        place_harry(w, time);
        camera_along_track(w, time);
    }
}

/// The refrigerator opened with its chain fixed: it rattles while Harry steps back from it and turns, the camera before
/// him and then behind him moving; at the end the flag of the shaken refrigerator, Harry's light back.
pub fn refrigerator_shakes(w: &mut World, s: &mut Services<'_>) {
    if (0..=6).contains(&step(w)) {
        if st(w).next_rattle == 0 {
            requests::play_at(w, s, RATTLE, REFRIGERATOR_PLACE, HALF, NO_FLAGS);
            let next = if step(w) == 6 {
                w.random.next_15_bits() % 409 + q12(0.1)
            } else {
                w.random.next_15_bits() % 3276 + q12(0.4)
            };
            st(w).next_rattle = next as i16;
        } else {
            count_down_rattle(w);
        }
    }
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                st(w).next_rattle = 0;
                set_story_flag(w, REFRIGERATOR_OPEN);
                w.events.borders.step = BORDERS_SHOWN;
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 | 3 => {
            if s0 == 2 {
                animate(w, Walker::Harry, 144);
                warp_camera(w, [q12(20.98), q12(-4.08), q12(-59.9)], [q12(18.56), q12(-1.07), q12(-60.94)]);
                w.harry.position[0] = q12(19.2);
                w.harry.position[2] = q12(-61.0);
                w.harry.rotation[1] = deg(-90.0);
                next_step(w);
            }
            events::wait(w, q12(2.5), false);
        }
        4 => {
            animate(w, Walker::Harry, 51);
            w.harry.rotation[1] = deg(90.0);
            warp_camera(w, [q12(16.37), q12(-2.56), q12(-60.41)], [q12(20.18), q12(-1.4), q12(-60.76)]);
            for i in [0, 2, 3, 5] {
                events::reset_tween(w, i);
            }
            set_story_flag(w, REFRIGERATOR_SCENE);
            next_step(w);
        }
        5 => {
            let x = events::tween_linear(w, q12(1.7701), q12(2.0), 0).wrapping_add(q12(16.37));
            let z = events::tween_linear(w, q12(-0.16), q12(2.0), 2).wrapping_add(q12(-60.41));
            events::move_camera(w, None, x, q12(-2.56), z, 0, 0, 0, 0, false);
            let x = events::tween_linear(w, q12(1.7801), q12(2.0), 0).wrapping_add(q12(20.18));
            let z = events::tween_linear(w, q12(-0.0301), q12(2.0), 2).wrapping_add(q12(-60.76));
            events::look_camera(w, None, x, q12(-1.4), z, 0, 0, 0, 0, false);
            events::wait(w, q12(2.0), false);
        }
        6 => events::wait(w, q12(2.0), false),
        7 => events::wait(w, q12(2.4), false),
        _ => {
            harry::unfreeze(w, s, 0);
            crate::set_play_state(w, PlayState::Gameplay);
            set_story_flag(w, REFRIGERATOR_SHAKEN);
            back_to_auto(w, false);
            fade_borders(w, FADE_START, false);
            w.environment.flare_off = false;
            light_on_chest(w);
            w.environment.attachment.strength = q12(1.0) as i16;
        }
    }
}

/// The time to the refrigerator's next rattle counted down by the frame's time, to 0.
fn count_down_rattle(w: &mut World) {
    let delta = w.clock.delta_time;
    let state = st(w);
    let left = state.next_rattle as i32 - delta;
    state.next_rattle = if left >= 0 { state.next_rattle.wrapping_sub(delta as i16) } else { 0 };
}

// ---- The steel plate ------------------------------------------------------------------------------------------------

/// The steel plate over the live wire unscrewed: the borders, the DMS, Harry's animation with the screwdriver, a turn's
/// sound every 1.2 seconds along the timeline, the fade out, the plate falling.
pub fn unscrew_plate(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                w.events.borders.step = BORDERS_SHOWN;
                cutscene_on(w);
                read_track(w, s, DRIVR);
                if !begin_wait(w, s, AfterLoads::ScrewdriverRead) {
                    return;
                }
                screwdriver_read_in(w, s);
            }
            advance(w, 0, 31, false, true);
            screw_sound(w, s);
        }
        2 => {
            fade_picture(w, FADE_AUTO, true, 0);
            advance(w, 0, 32, true, false);
            screw_sound(w, s);
        }
        3 | 4 => {
            if s0 == 3 {
                requests::play_at(w, s, PLATE_FALLS, PLATE_PLACE, HALF, NO_FLAGS);
                next_step(w);
            }
            events::wait(w, q12(0.5), false);
        }
        _ => {
            harry::unfreeze(w, s, 1);
            crate::set_play_state(w, PlayState::Gameplay);
            back_to_auto(w, true);
            st(w).timeline.time = -1;
            set_story_flag(w, super::PLATE_UNSCREWED_FLAG);
            fade_picture(w, FADE_START, false, 0);
            fade_borders(w, FADE_START, false);
        }
    }
    unscrew_rest(w, s);
}

/// The screwdriver's track in: Harry's animation, the first sound's time, the timeline at 0.
fn screwdriver_read_in(w: &mut World, s: &mut Services<'_>) {
    take_track(w, s);
    animate(w, Walker::Harry, 148);
    fade_picture(w, FADE_START, false, 0);
    let state = st(w);
    state.next_screw_sound = q12(0.3) as i16;
    state.timeline.time = 0;
    next_step(w);
}

/// The tick's end: while the timeline runs Harry and the camera along it.
fn unscrew_rest(w: &mut World, _s: &mut Services<'_>) {
    let time = st(w).timeline.time;
    if time >= 0 {
        place_harry(w, time);
        camera_along_track(w, time);
    }
}

/// The screwdriver's turn sound when its time is up (then 1.2 seconds to the next), else the time counting down.
fn screw_sound(w: &mut World, s: &mut Services<'_>) {
    let delta = w.clock.delta_time;
    if st(w).next_screw_sound == 0 {
        requests::play_at(w, s, SCREW_TURN, SCREW_PLACE, HALF, NO_FLAGS);
        st(w).next_screw_sound = q12(1.2) as i16;
    } else {
        let state = st(w);
        state.next_screw_sound = state.next_screw_sound.wrapping_sub(delta as i16);
        if state.next_screw_sound < 0 {
            state.next_screw_sound = 0;
        }
    }
}

// ---- The hidden room ------------------------------------------------------------------------------------------------

/// The hidden room: its DMS, the first ghost doctor (his own bones), Dahlia and Kaufmann loaded and all four placed, the
/// borders, the flashlight on but the light following its track (at 0.6), Harry hidden; "Everything is going according to
/// plan. Sheltered in the womb." with the bed's cover drawn; the four gone, the bed drawn and the picture fading away.
/// While the timeline runs the frame's time is halved and the camera's look-at point follows. The skip button jumps to
/// the fade out from step 2 to 7.
pub fn hidden_room(w: &mut World, s: &mut Services<'_>) {
    if (2..8).contains(&step(w)) && skip_pressed(w) {
        requests::request(w, s, CUTSCENE_SOUNDS_END);
        set_step(w, 9);
    }
    let s0 = step(w);
    match s0 {
        0 => {
            harry::freeze(w, s);
            let state = st(w);
            state.timeline.voice_line = 0;
            state.picture_light = q12(1.0) as i16;
            read_track(w, s, HIDDEN1);
            if !begin_wait(w, s, AfterLoads::HiddenRead) {
                return;
            }
            hidden_read_in(w, s);
            if !begin_wait(w, s, AfterLoads::HiddenModels) {
                return;
            }
            hidden_models_in(w, s);
        }
        1 | 2 => {
            if s0 == 1 {
                animate(w, Walker::Character(1), 5);
                animate(w, Walker::Character(0), 5);
                animate(w, Walker::Character(2), 0);
                animate(w, Walker::Character(3), 0);
                animate(w, Walker::Harry, 51);
                show_harry(w, false);
                next_step(w);
            }
            fade_picture(w, FADE_AUTO, false, 0);
            add_cover(w);
        }
        3 => {
            say(w, s, 47, &HIDDEN_ROOM_VOICES);
            add_cover(w);
        }
        4 => {
            add_cover(w);
            crate::effects::keep_picture(w);
            next_step(w);
        }
        5 | 6 => {
            if s0 == 5 {
                for i in [1, 0, 2, 3] {
                    chars::despawn(w, i);
                }
                next_step(w);
            }
            add_bed(w);
            // The kept picture over this one, fading (half its brightness a second), and the trail of the frame before.
            let level = (st(w).picture_light as i32 >> 5) as u8;
            crate::effects::lay_kept_picture(w, level);
            crate::effects::draw_trail(w, 0);
            let delta = w.clock.delta_time;
            let state = st(w);
            state.picture_light = state.picture_light.wrapping_sub(maths::mul_fixed(delta, q12(0.5)) as i16);
            if state.picture_light < 0 {
                next_step(w);
                set_story_flag(w, HIDDEN_ROOM_SEEN);
                events::animate(w, AnimCommand::Lock, Walker::Harry, 0, false);
            }
        }
        7 => events::wait(w, q12(1.5), false),
        8 => set_step(w, -1),
        9 => fade_picture(w, FADE_AUTO, true, 0),
        _ => {
            if s0 == 10 {
                for i in [1, 0, 2, 3] {
                    chars::despawn(w, i);
                }
                fade_picture(w, FADE_START, false, 0);
                set_story_flag(w, HIDDEN_ROOM_SEEN);
                next_step(w);
            }
            events::animate(w, AnimCommand::Unlock, Walker::Harry, 0, false);
            harry::unfreeze(w, s, 0);
            crate::set_play_state(w, PlayState::Gameplay);
            show_harry(w, true);
            back_to_auto(w, false);
            fade_borders(w, FADE_START, false);
            w.environment.flare_off = false;
            light_on_chest(w);
            w.environment.attachment.strength = q12(1.0) as i16;
            st(w).timeline.time = -1;
            chars::free_models(w, s);
        }
    }
    hidden_rest(w, s);
}

/// The hidden room's track in, the timeline at 0, the models asked.
fn hidden_read_in(w: &mut World, s: &mut Services<'_>) {
    take_track(w, s);
    st(w).timeline.time = 0;
    chars::free_models(w, s);
    chars::load_model(w, s, GHOST_DOCTOR);
    chars::load_model(w, s, DAHLIA);
    chars::load_model(w, s, KAUFMANN);
}

/// The hidden room's models in: the four placed, the borders, the light's track, on at 0.6.
fn hidden_models_in(w: &mut World, _s: &mut Services<'_>) {
    chars::spawn(w, KAUFMANN, 0, q12(140.0), q12(-60.0), 0, 3);
    chars::spawn(w, DAHLIA, 0, q12(140.0), q12(-60.0), 0, 3);
    chars::spawn(w, GHOST_DOCTOR, 0, q12(140.0), q12(-60.0), 0, 3);
    chars::spawn(w, GHOST_DOCTOR, 1, q12(140.0), q12(-60.0), 0, 3);
    fade::fade_in_default_speed(w);
    w.events.borders.step = BORDERS_SHOWN;
    cutscene_on(w);
    light_in_world(w, 0.6);
    w.environment.flare_off = true;
    flashlight_on(w);
    next_step(w);
}

/// The bed's cover drawn for the scene.
fn add_cover(w: &mut World) {
    let model = st(w).cover_model;
    map::add_object(w, model, COVER.1, [0; 3]);
}

/// The bed drawn as its picture fades.
fn add_bed(w: &mut World) {
    let model = st(w).bed_model;
    map::add_object(w, model, BED.1, BED.2);
}

/// The tick's end: while the timeline runs the frame's time halved, the four and Harry along it, the light on its track,
/// the camera looking from Harry's head at the next update.
fn hidden_rest(w: &mut World, _s: &mut Services<'_>) {
    let time = st(w).timeline.time;
    if time < 0 {
        return;
    }
    w.clock.delta_time >>= 1;
    place_harry(w, time);
    along_track(w, 1, DARIA_TRACK);
    along_track(w, 0, KAUFMANN_TRACK);
    along_track(w, 2, DOCTOR_1_TRACK);
    along_track(w, 3, DOCTOR_2_TRACK);
    light_along_track(w);
    w.camera.look_from_head_next();
}

// ---- The hallway ----------------------------------------------------------------------------------------------------

/// The hallway: Harry's weapon away, the DMS, Alessa and Dahlia loaded and placed, the light following its track (at 0.8),
/// Harry hidden at first; Alessa's and Dahlia's lines along the timeline at 5 keyframes a second; both fade away together.
/// Harry turns 16.88 degrees more than his track each frame of the timeline. The skip button jumps to the fade out from
/// step 3 to 10.
pub fn hallway(w: &mut World, s: &mut Services<'_>) {
    if (3..11).contains(&step(w)) && skip_pressed(w) {
        set_step(w, 11);
    }
    let s0 = step(w);
    match s0 {
        0 => {
            harry::freeze(w, s);
            st(w).timeline.voice_line = 0;
            flashlight_on(w);
            w.events.borders.step = BORDERS_SHOWN;
            fade::fade_in_default_speed(w);
            cutscene_on(w);
            show_held(w, false);
            harry::empty_hand(w);
            read_track(w, s, HALLWAY);
            if !begin_wait(w, s, AfterLoads::HallwayRead) {
                return;
            }
            hallway_read_in(w, s);
            if !begin_wait(w, s, AfterLoads::HallwayModels) {
                return;
            }
            hallway_models_in(w, s);
        }
        1 => {
            animate(w, Walker::Character(0), 6);
            animate(w, Walker::Character(1), 25);
            animate(w, Walker::Harry, 51);
            show_harry(w, false);
            say(w, s, 62, &HALLWAY_VOICES);
            next_step(w);
        }
        2 | 3 => {
            if s0 == 2 {
                fade_picture(w, FADE_START, false, q12(0.6));
                next_step(w);
            }
            say(w, s, 62, &HALLWAY_VOICES);
            advance_at(w, 5.0, 0, 32, true, false);
        }
        4 | 5 => {
            if s0 == 4 {
                animate(w, Walker::Character(0), 8);
                animate(w, Walker::Character(1), 27);
                show_harry(w, true);
                next_step(w);
            }
            say(w, s, 67, &HALLWAY_VOICES);
            advance_at(w, 5.0, 33, 59, true, false);
        }
        6 => advance_at(w, 5.0, 33, 59, true, true),
        7 | 8 => {
            if s0 == 7 {
                animate(w, Walker::Character(0), 10);
                animate(w, Walker::Character(1), 12);
                st(w).timeline.time = q12(60.0);
                maps::clear_story_flag(w, HALLWAY_SEEN);
                next_step(w);
            }
            say(w, s, 68, &HALLWAY_VOICES);
        }
        9 => {
            st(w).timeline.time = q12(61.0);
            set_story_flag(w, HALLWAY_SEEN);
            say(w, s, 71, &HALLWAY_VOICES);
        }
        10 => {
            let delta = w.clock.delta_time;
            let quarter = maths::mul_fixed(delta, q12(0.25)) as i16;
            for i in [1usize, 0] {
                if let Some(c) = w.chars.list.get_mut(i) {
                    c.fade = c.fade.wrapping_add(quarter);
                }
            }
            if w.chars.list.first().is_some_and(|c| c.fade as i32 > q12(1.0)) {
                for i in [0usize, 1] {
                    if let Some(c) = w.chars.list.get_mut(i) {
                        c.fade = q12(1.0) as i16;
                    }
                }
                crate::end_play_steps(w);
            }
        }
        11 => fade_picture(w, FADE_AUTO, true, 0),
        _ => {
            if s0 == 12 {
                fade_picture(w, FADE_START, false, 0);
                next_step(w);
            }
            harry::unfreeze(w, s, 0);
            crate::set_play_state(w, PlayState::Gameplay);
            back_to_auto(w, true);
            fade_borders(w, FADE_START, false);
            chars::despawn(w, 0);
            chars::despawn(w, 1);
            chars::free_models(w, s);
            w.environment.flare_off = false;
            light_on_chest(w);
            w.environment.attachment.strength = q12(1.0) as i16;
            st(w).timeline.time = -1;
            requests::request(w, s, CUTSCENE_SOUNDS_END);
            set_story_flag(w, HALLWAY_SEEN);
            show_held(w, true);
            harry::restore_weapon(w);
            show_harry(w, true);
        }
    }
    hallway_rest(w, s);
}

/// The hallway's track in, the models asked.
fn hallway_read_in(w: &mut World, s: &mut Services<'_>) {
    take_track(w, s);
    st(w).timeline.time = 0;
    chars::free_models(w, s);
    chars::load_model(w, s, GHOST_CHILD_ALESSA);
    chars::load_model(w, s, DAHLIA);
}

/// The hallway's models in: the two placed, the light's track, on at 0.8; the scene's flag, its first line.
fn hallway_models_in(w: &mut World, s: &mut Services<'_>) {
    chars::spawn(w, GHOST_CHILD_ALESSA, 0, q12(100.0), q12(-100.0), 0, 3);
    chars::spawn(w, DAHLIA, 0, q12(100.0), q12(-100.0), 0, 3);
    light_in_world(w, 0.8);
    set_story_flag(w, HALLWAY_SEEN);
    say(w, s, 62, &HALLWAY_VOICES);
    next_step(w);
}

/// The tick's end: while the timeline runs Harry, Alessa, Dahlia, the light and the camera along it; Harry turned 16.88
/// degrees more than his track.
fn hallway_rest(w: &mut World, _s: &mut Services<'_>) {
    let time = st(w).timeline.time;
    if time < 0 {
        return;
    }
    place_harry(w, time);
    along_track(w, 0, ALESSA_TRACK);
    along_track(w, 1, DAHLIA_TRACK);
    light_along_track(w);
    camera_along_track(w, time);
    w.harry.rotation[1] = w.harry.rotation[1].wrapping_add(deg(16.88));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::testing::world;
    use crate::records::maps::Map;
    use crate::maps::places::map7_s02::{NAME, SKIP};

    fn world_here() -> World {
        let mut w = world(Map { name: NAME.into(), ..Map::default() });
        w.map.name = NAME.into();
        w
    }

    /// The rattle's time counts down by the frame's time, stopping at 0.
    #[test]
    fn the_rattle_counts_down() {
        let mut w = world_here();
        st(&mut w).next_rattle = 200;
        count_down_rattle(&mut w);
        assert_eq!(st(&mut w).next_rattle, 200 - 136);
        count_down_rattle(&mut w);
        assert_eq!(st(&mut w).next_rattle, 0);
    }

    /// Lisa's scene is skippable from step 4 to 20 only; before it the skip button does nothing.
    #[test]
    fn lisa_skips_only_in_her_steps() {
        let mut w = world_here();
        w.input.pads = vec![crate::input::Pad::default()];
        w.options.controls[SKIP] = engine::controller::Buttons::NORTH;
        w.input.pads[0].pressed = engine::controller::Buttons::NORTH;
        w.states.play_steps[0] = 2;
        crate::chars::testing::with_services(std::path::Path::new("/nonexistent"), |s| lisa_scene(&mut w, s));
        assert_eq!(w.states.play_steps[0], 2);
        w.states.play_steps[0] = 10;
        crate::chars::testing::with_services(std::path::Path::new("/nonexistent"), |s| lisa_scene(&mut w, s));
        assert_eq!(w.states.play_steps[0], 22);
    }

    /// Each scene of this place looks at the skip button in its own steps only, and counts each look (the X note's hold
    /// to skip, `xnote::skippable`; Version 1's same scenes did not count: reference/v1/native/src/maps/map7_s02/
    /// scenes.rs:219, :370, :543, :591, :956, :1203). The videotape's one step ends on the cancel button too.
    #[test]
    fn the_scenes_count_their_skip_checks() {
        crate::xnote::counts_only_where_skippable(world_here, &[
            ("lisa_scene", lisa_scene, &[4, 20], &[3, 21]),
            ("bloody_lisa", bloody_lisa, &[2, 15], &[1, 16]),
            ("videotape", videotape, &[8], &[7, 9]),
            ("ghost_child", ghost_child, &[1, 13], &[0, 14]),
            ("hidden_room", hidden_room, &[2, 7], &[1, 8]),
            ("hallway", hallway, &[3, 10], &[2, 11]),
        ]);
    }
}
