// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! What every place's script does the same way, one rule: the event's step and flags, Harry given back, the fades and
//! messages of a scene, a cutscene's track (the camera, Harry and the others along it), the light placed by a scene, and
//! an event's wait for the file queue inside its tick. Each place's own numbers stay in its module.
//!
//! Facts: Version 2's maps/mod.rs and event/ helpers (the same calls the places make), their use in each place.

use engine::Services;

use crate::anim::cutscene;
use crate::chars;
use crate::events::{self, FADE_AUTO, FADE_BLACK, PictureCommand, story_flag};
use crate::files::Asked;
use crate::maps::clear_story_flag;
use crate::maths::{self, Vector};
use crate::records::anims::Cutscene;
use crate::{PlayState, World, harry};

/// `x` in 4096ths, as the game writes it (`x * 4096` in single precision, cut toward zero).
pub const fn q12(x: f32) -> i32 {
    (x * 4096.0) as i32
}

/// `degrees` as an angle (4096 to a turn), the same way.
pub const fn deg(degrees: f32) -> i16 {
    (degrees / 360.0 * 4096.0) as i32 as i16
}

/// The tracks' character names the scenes all use.
pub const HERO: &[u8] = b"HERO";

// ---- The event's step and flags --------------------------------------------------------------------------------------

/// Story flag `f` is set.
pub fn flag(w: &World, f: i32) -> bool {
    story_flag(w, f)
}

/// Story flag `f` set.
pub fn set_flag(w: &mut World, f: i32) {
    w.save.set_story_flag(f);
}

/// Story flag `f` cleared.
pub fn clear_flag(w: &mut World, f: i32) {
    clear_story_flag(w, f);
}

/// The event's step.
pub fn step(w: &World) -> i32 {
    w.states.play_steps[0]
}

/// The event's sub-step.
pub fn sub_step(w: &World) -> i32 {
    w.states.play_steps[1]
}

/// The event's step moved on.
pub fn next_step(w: &mut World) {
    crate::next_play_step(w);
}

/// The event's step set to `step`.
pub fn set_step(w: &mut World, step: i32) {
    crate::set_play_step(w, step);
}

/// Harry given his control back and play going on (`idle`: he stands idle).
pub fn back_to_play(w: &mut World, s: &mut Services<'_>, idle: u32) {
    harry::unfreeze(w, s, idle);
    crate::set_play_state(w, PlayState::Gameplay);
}

/// Back to the automatic camera, with the logical screen's projection.
pub fn back_to_auto(w: &mut World, warp: bool) {
    let height = w.view.screen.height as i32;
    w.camera.back_to_auto(warp, height);
}

/// A fade of the picture or the borders: command, out or in, kind, on the step.
pub fn fade(w: &mut World, command: u32, fade_out: bool, kind: i32) {
    events::screen_fade(w, command, fade_out, kind, 0, false);
}

/// A fade on the event's counters: the picture to black (or back), on the step.
pub fn fade_auto(w: &mut World, out: bool) {
    fade(w, FADE_AUTO, out, FADE_BLACK);
}

/// A map message with no choice, on the step.
pub fn say(w: &mut World, s: &mut Services<'_>, message: i32) {
    events::show_message(w, s, false, message, 0, 0, 0, false);
}

/// A map message asking a yes or no: `yes` and `no` the steps it goes to (the game's first and second choice).
pub fn ask(w: &mut World, s: &mut Services<'_>, message: i32, yes: i32, no: i32) {
    events::show_message(w, s, true, message, yes, no, 0, false);
}

/// A still picture command, on the step.
pub fn picture(w: &mut World, s: &mut Services<'_>, command: PictureCommand, file: i32) {
    events::picture(w, s, command, file, false);
}

/// Whether the enter or cancel button was pressed this frame.
pub fn confirm_pressed(w: &World) -> bool {
    let pressed = w.input.pads.first().map(|p| p.pressed).unwrap_or_default();
    pressed.any(w.options.controls[0] | w.options.controls[1])
}

/// The skip button's place in the controls.
const SKIP: usize = 2;

/// Whether the skip button was pressed this frame.
pub fn skip_pressed(w: &World) -> bool {
    crate::xnote::skippable(true);
    let pressed = w.input.pads.first().map(|p| p.pressed).unwrap_or_default();
    pressed.any(w.options.controls[SKIP])
}

/// An animation command on Harry or the character at `who`, on the step.
pub fn animate(w: &mut World, who: events::Walker, state: i32) {
    events::animate(w, events::AnimCommand::SetState, who, state, false);
}

// ---- The scene's light -----------------------------------------------------------------------------------------------

/// The light turned at `target`: its pitch and heading from where it stands, no roll (the same for every scene).
pub fn aim_light_at(w: &mut World, target: Vector) {
    let place = w.environment.attachment.place;
    let dy = target[1].wrapping_sub(place[1]);
    let level = crate::maps::distance_q6(target[0].wrapping_sub(place[0]), target[2].wrapping_sub(place[2]));
    let heading = maths::atan2(target[0].wrapping_sub(place[0]), target[2].wrapping_sub(place[2]));
    let pitch = maths::atan2(dy, level).wrapping_neg();
    w.environment.attachment.angles = [pitch as i16, heading as i16, 0];
}

/// The light set at `at` in the world, turned by `pitch` and `heading`, no roll.
pub fn place_light(w: &mut World, at: Vector, pitch: i16, heading: i16) {
    let light = &mut w.environment.attachment;
    light.bone = None;
    light.turn_bone = None;
    light.place = at;
    light.angles = [pitch, heading, 0];
}

// ---- A scene's track ------------------------------------------------------------------------------------------------

/// The running scene's track: the file asked for, the track once in, its time (4096ths of a keyframe, -1: none), the
/// camera's targets along it and the voice line of the running spoken message. Each scene fetches its own track (one at
/// a time, as the game keeps one buffer); fresh as a place's file is read.
#[derive(Clone, Debug, Default)]
pub struct Track {
    pub read: Option<Asked>,
    pub cutscene: Option<Cutscene>,
    pub time: i32,
    pub camera_target: Vector,
    pub look_target: Vector,
    pub voice_line: u8,
    /// An event's wait for the file queue inside its tick: what it does once it is over (each place's own numbers).
    pub waiting: Option<u32>,
    /// A map point moved by the place's script (the game writes the map's point itself): its number and where it now is.
    pub moved_point: Option<(usize, crate::play::Point)>,
}

/// Track `name` asked for; the event's tick waits for it (`take_track` once in).
pub fn read_track(w: &mut World, s: &mut Services<'_>, name: &str) {
    let asked = w.files.request_record::<Cutscene>(s.loads, name);
    w.track.read = Some(asked);
}

/// The track asked for taken once in.
pub fn take_track(w: &mut World, s: &mut Services<'_>) {
    if let Some(asked) = w.track.read.take() {
        w.track.cutscene = s.loads.take::<Cutscene>(asked.load);
    }
}

/// Where the track's character `name` is at `time` (zeros where the track has none, as the game takes them).
pub fn on_track(w: &World, name: &[u8], time: i32) -> (Vector, [i16; 3]) {
    w.track.cutscene.as_ref().and_then(|t| cutscene::character(t, name, time)).unwrap_or_default()
}

/// Harry placed along the track at `time`.
pub fn harry_on_track(w: &mut World, time: i32) {
    let (position, rotation) = on_track(w, HERO, time);
    w.harry.position = position;
    w.harry.rotation = rotation;
}

/// The character at `who` placed along the track's character `name` at `time`.
pub fn character_on_track(w: &mut World, who: usize, name: &[u8], time: i32) {
    let (position, rotation) = on_track(w, name, time);
    if let Some(c) = w.chars.list.get_mut(who) {
        c.position = position;
        c.rotation = rotation;
    }
}

/// The camera along the track at `time`, warped there: its projection, its place and what it looks at.
pub fn camera_on_track(w: &mut World, time: i32) {
    let Some((at, along)) = w.track.cutscene.as_ref().map(|t| (cutscene::camera_at(t, time), crate::camera::Along::track(t, time)))
    else {
        return;
    };
    w.track.camera_target = at.position;
    w.track.look_target = at.look_at;
    w.camera.set_projection(at.projection as i16);
    w.camera.move_along(at.position, None, along);
    w.camera.look_along(at.look_at, None, along);
}

/// The light along its track `light`, turned to its target's track `target` at `time`.
pub fn light_on_track(w: &mut World, light: &[u8], target: &[u8], time: i32) {
    let (at, angles) = on_track(w, light, time);
    let (aim, _) = on_track(w, target, time);
    place_light(w, at, angles[0], angles[1]);
    aim_light_at(w, aim);
}

/// The track's time moved on by the event's command: at `speed` keyframes a second from `start` to `end` (4096ths),
/// held at the end if `clamp`, the step on at the end if `then_next`.
pub fn advance_track(w: &mut World, speed: i32, start: i32, end: i32, clamp: bool, then_next: bool) {
    let time = w.track.time;
    w.track.time = events::advance_cutscene_timer(w, time, speed, start, end, clamp, then_next);
}

/// A spoken message of the scene, its voice commands `voices`, on the step.
pub fn say_spoken(w: &mut World, s: &mut Services<'_>, message: i32, voices: &[u16]) {
    let line = w.track.voice_line;
    w.track.voice_line = events::show_spoken_message(w, s, message, voices, line);
}

// ---- An event's wait for the file queue inside its tick ---------------------------------------------------------------

/// The wait for the file queue, models set up as they come; true once over.
fn wait_over(w: &mut World, s: &mut Services<'_>) -> bool {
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

/// An event's wait begun: `then` is what it does once over (the place's own number, read by `resume`). True if the
/// queue was already empty and the tick goes on; false while the next frames' resumes wait.
pub fn begin_wait(w: &mut World, s: &mut Services<'_>, then: u32) -> bool {
    w.track.waiting = Some(then);
    if wait_over(w, s) {
        w.track.waiting = None;
        true
    } else {
        false
    }
}

/// An event waiting for the file queue inside its tick (a place's `waits_for_loads` hook).
pub fn waits_for_loads(w: &World) -> bool {
    w.track.waiting.is_some()
}

/// The tick resumed in an event's wait: the number `begin_wait` was given once the wait is over, else none (the place's
/// `resume` hook runs that number's continuation and answers true).
pub fn resume_wait(w: &mut World, s: &mut Services<'_>) -> Option<u32> {
    let then = w.track.waiting?;
    if !wait_over(w, s) {
        return None;
    }
    w.track.waiting = None;
    Some(then)
}
