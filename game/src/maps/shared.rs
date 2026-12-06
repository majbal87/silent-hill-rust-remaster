// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! What the places' scripts share: the event's steps as the game writes them, a cutscene's track, and the wait for the
//! file queue inside an event's tick. Facts: Version 2's maps/mod.rs, anim/dms.rs and fs/queue.rs.
//!
//! An event function is a play state's function run once a frame through its steps. Where the game waits for the file
//! queue inside a step, the rest of the step cannot run in that tick: `wait_then` names what comes after the wait, the
//! tick is held (`frame::wait_for_loads`), and once the queue is empty the place's row `resume` hook runs it. A place
//! using this names `shared::waits_for_loads` and `shared::resume` in its row and keeps a `Script` in its state (the
//! place table's `MapState::script`).

use engine::Services;
use engine::draw2d::{Blend, Draw, DrawKind, Rect, Shape, Tint};

use crate::anim::cutscene;
use crate::events::{self, FADE_AUTO, FADE_BLACK, FADE_START, FADE_WAIT, PictureCommand};
use crate::fade::{PICTURE_LAYER, at};
use crate::files::Asked;
use crate::maps::elevator::Car;
use crate::maps::places::Hook;
use crate::maths::{self, Vector};
use crate::records::anims::Cutscene;
use crate::{PlayState, World, chars, fade, harry};

/// `x` in 4096ths, as the game writes it (`x * 4096` in single precision, cut toward zero).
pub const fn q12(x: f32) -> i32 {
    (x * 4096.0) as i32
}

/// `x` in 256ths, the same way.
pub const fn q8(x: f32) -> i32 {
    (x * 256.0) as i32
}

/// `degrees` as an angle (4096 to a turn), the same way.
pub const fn deg(degrees: f32) -> i16 {
    (degrees / 360.0 * 4096.0) as i32 as i16
}

/// What every scripted place keeps: the cutscene's time and track, the track asked for, what follows the wait for the
/// file queue, and the elevator's car (the places that have one).
#[derive(Clone, Debug, Default)]
pub struct Script {
    pub time: i32,
    pub track: Option<Cutscene>,
    pub track_read: Option<Asked>,
    pub after_loads: Option<Hook>,
    pub elevator: Car,
    /// The panels' cursor picture, asked once.
    pub panel_cursor: Option<u32>,
}

/// The running place's `Script` (every place naming `resume` keeps one).
pub fn script(w: &mut World) -> &mut Script {
    w.maps.script().expect("a place with a script")
}

pub fn flag(w: &World, f: i32) -> bool {
    events::story_flag(w, f)
}

/// The event's main step.
pub fn step(w: &World) -> i32 {
    w.states.play_steps[0]
}

pub fn next_step(w: &mut World) {
    crate::next_play_step(w);
}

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

/// A fade on the event's counters, on the step.
pub fn fade_auto(w: &mut World, out: bool) {
    events::screen_fade(w, FADE_AUTO, out, FADE_BLACK, 0, false);
}

/// A map message with no choice.
pub fn say(w: &mut World, s: &mut Services<'_>, message: i32) {
    events::show_message(w, s, false, message, 0, 0, 0, false);
}

/// A still picture command, on the step.
pub fn picture(w: &mut World, s: &mut Services<'_>, command: PictureCommand, file: i32) {
    events::picture(w, s, command, file, false);
}

/// The buttons pressed this frame among `buttons` of the options' controls.
fn pressed(w: &World, buttons: engine::controller::Buttons) -> bool {
    w.input.pads.first().is_some_and(|p| p.pressed.any(buttons))
}

/// Whether the enter or cancel button was pressed this frame.
pub fn confirm_pressed(w: &World) -> bool {
    pressed(w, w.options.controls[0] | w.options.controls[1])
}

/// Whether the skip button was pressed this frame.
pub fn skip_pressed(w: &World) -> bool {
    crate::xnote::skippable(true);
    pressed(w, w.options.controls[SKIP])
}

/// The skip button's place in the controls.
const SKIP: usize = 2;

/// The left stick as the panels' cursors read it (x then y; right and down positive): the input's one rule, its push
/// past the dead zone with the direction buttons standing in.
pub fn left_stick(w: &World) -> (i32, i32) {
    crate::input::left_stick_push(w)
}

/// A cursor's move this frame for a stick's reading, as the panels' cursors move.
pub fn cursor_step(reading: i32) -> i32 {
    (reading * 16384) / 75
}

/// A place in the world `at` on the running event's map point, 1.2 m up.
pub fn at_event_point(w: &World) -> Vector {
    crate::maps::doors::event_door(w)
}

// ---- The cutscene's track --------------------------------------------------------------------------------------------

/// Track `name` (its file's name, such as `cutscenes/LOCKER`) asked for; the wait that follows takes it.
pub fn read_track(w: &mut World, s: &mut Services<'_>, name: &str) {
    let asked = w.files.request_record::<Cutscene>(s.loads, name);
    script(w).track_read = Some(asked);
}

/// Where the track's character `name` is at `time` (zeros where the track has none, as the game takes them).
pub fn on_track(w: &mut World, name: &[u8], time: i32) -> (Vector, [i16; 3]) {
    script(w).track.as_ref().and_then(|t| cutscene::character(t, name, time)).unwrap_or_default()
}

/// Harry placed along the track's character `name` at `time`.
pub fn place_harry(w: &mut World, name: &[u8], time: i32) {
    let (position, rotation) = on_track(w, name, time);
    w.harry.position = position;
    w.harry.rotation = rotation;
}

/// The first character placed along the track's character `name` at `time`.
pub fn place_first(w: &mut World, name: &[u8], time: i32) {
    let (position, rotation) = on_track(w, name, time);
    let c = crate::maps::first_character(w);
    c.position = position;
    c.rotation = rotation;
}

/// The camera along the track at `time`, warped there: its projection, its place and what it looks at.
pub fn camera_along_track(w: &mut World, time: i32) -> Option<cutscene::CameraAt> {
    let (at, along) = script(w).track.as_ref().map(|t| (cutscene::camera_at(t, time), crate::camera::Along::track(t, time)))?;
    w.camera.set_projection(at.projection as i16);
    w.camera.move_along(at.position, None, along);
    w.camera.look_along(at.look_at, None, along);
    Some(at)
}

/// The track's time moved on at `speed` keyframes a second up to `end`; at the end, the next step when `then_next`.
pub fn advance_timer(w: &mut World, speed: i32, end: i32, then_next: bool) {
    let delta_time = w.clock.delta_time;
    let state = script(w);
    let time = state.time.wrapping_add(maths::mul_fixed(delta_time, speed));
    state.time = time.min(end);
    if then_next && state.time >= end {
        next_step(w);
    }
}

// ---- The wait for the file queue inside an event's tick ---------------------------------------------------------------

/// What follows the wait: the tick is held until the file queue is empty, the characters' models set up, the track
/// taken, then `then` runs.
pub fn wait_then(w: &mut World, s: &mut Services<'_>, then: Hook) {
    script(w).after_loads = Some(then);
    if loads_over(w, s) {
        finish_wait(w, s);
    }
}

/// An event waiting for the file queue inside its tick: the place's row names this.
pub fn waits_for_loads(w: &World) -> bool {
    w.maps.script_ref().is_some_and(|script| script.after_loads.is_some())
}

/// The tick resumed in an event's wait for the file queue: the place's row names this. True once the wait is over and
/// the event's function has run to its end (false if what followed began another wait).
pub fn resume(w: &mut World, s: &mut Services<'_>) -> bool {
    if !loads_over(w, s) {
        return false;
    }
    finish_wait(w, s);
    !waits_for_loads(w)
}

/// The game's wait, the characters' models set up after it and their pictures waited for too; true once over.
fn loads_over(w: &mut World, s: &mut Services<'_>) -> bool {
    loop {
        if !crate::frame::wait_for_loads(w, s) {
            return false;
        }
        chars::finish_loads(w, s);
        if w.files.length() == 0 {
            return true;
        }
    }
}

/// The wait over: the track taken, and what follows it.
fn finish_wait(w: &mut World, s: &mut Services<'_>) {
    if let Some(asked) = script(w).track_read.take() {
        let track = s.loads.take::<Cutscene>(asked.load);
        script(w).track = track;
    }
    if let Some(then) = script(w).after_loads.take() {
        then(w, s);
    }
}

/// The panel's cursor drawn at (`x`, `y`) on a panel's picture (the sprite the panels use: the elevator's, the
/// piano's, the blood pack's plates), its picture asked once and kept in the place's `Script`.
pub fn draw_panel_cursor(w: &mut World, s: &mut Services<'_>, x: i32, y: i32) {
    let asked = match script(w).panel_cursor {
        Some(asked) => asked,
        None => {
            let asked = ask_panel_cursor(w, s);
            script(w).panel_cursor = Some(asked);
            asked
        }
    };
    draw_panel_cursor_of(w, s, asked, x, y);
}

/// The panels' cursor's picture asked for: the number a place with no `Script` keeps for `draw_panel_cursor_of`.
pub fn ask_panel_cursor(w: &mut World, s: &mut Services<'_>) -> u32 {
    let name = w.data.record_name(PANEL_CURSOR_FILE);
    w.files.request_picture(s.loads, &name)
}

/// The panels' cursor drawn at (`x`, `y`) from its picture `asked` (nothing until it is read).
pub fn draw_panel_cursor_of(w: &mut World, s: &mut Services<'_>, asked: u32, x: i32, y: i32) {
    let Some(tex) = w.files.picture(asked) else { return };
    let (left, right, top, bottom) = (x - PANEL_CURSOR_HALF, x + PANEL_CURSOR_HALF, y - PANEL_CURSOR_HALF, y + PANEL_CURSOR_HALF);
    let canvas = &mut *s.canvas;
    let dst = [at(canvas, left, top), at(canvas, right, top), at(canvas, left, bottom), at(canvas, right, bottom)];
    canvas.add(Draw {
        layer: PICTURE_LAYER - 1,
        blend: Blend::Opaque,
        dither: false,
        kind: PANEL_CURSOR_KIND,
        shape: Shape::Picture { tex, src: PANEL_CURSOR_TEXELS, dst, tint: Tint { r: 1.0, g: 1.0, b: 1.0 } },
    });
}

/// The panels' cursor: its picture's file (the effects' picture, through its first colour table as the game draws it),
/// its half size on the screen, its texels in the picture and the draw's tag.
const PANEL_CURSOR_FILE: i32 = 1799;
const PANEL_CURSOR_HALF: i32 = 8;
const PANEL_CURSOR_TEXELS: Rect = Rect { x: 0, y: 64, width: 32, height: 32 };
const PANEL_CURSOR_KIND: DrawKind = DrawKind(72);

/// The light (off any bone, at its attachment's place) turned to look at `target`.
pub fn aim_light_at(w: &mut World, target: Vector) {
    let [lx, ly, lz] = w.environment.attachment.place;
    let (dx, dz) = (target[0].wrapping_sub(lx), target[2].wrapping_sub(lz));
    let level = crate::maps::distance_q6(dx, dz);
    let pitch = maths::atan2(target[1].wrapping_sub(ly), level).wrapping_neg() as i16;
    let heading = maths::atan2(dx, dz) as i16;
    w.environment.attachment.angles = [pitch, heading, 0];
}

/// Fades to black at `speed` and reads the still picture `file` meanwhile, then waits for black (on the sub-step).
pub fn load_picture_in_black(w: &mut World, s: &mut Services<'_>, file: i32, speed: i32) {
    match w.states.play_steps[1] {
        sub @ (0 | 1) => {
            if sub == 0 {
                events::screen_fade(w, FADE_START, true, FADE_BLACK, speed, false);
                crate::next_play_step_at(w, 1);
            }
            events::picture(w, s, PictureCommand::Auto, file, true);
        }
        _ => events::screen_fade(w, FADE_WAIT, true, FADE_BLACK, 0, false),
    }
}

/// The elevator's six door halves drawn from the `Car` at (`x`, 0, each half's own z), put back shut at `closed_z` once
/// play goes on; `models` are the halves', in the order the elevator slides them.
pub fn draw_elevator_doors(w: &mut World, models: &[usize; 6], x: i32, closed_z: i32) {
    if w.states.play_state == PlayState::Gameplay && script(w).elevator.door_z[0] != closed_z {
        script(w).elevator.door_z = [closed_z; 6];
    }
    let door_z = script(w).elevator.door_z;
    for (i, &model) in models.iter().enumerate() {
        crate::map::add_object(w, model, [x, 0, door_z[i]], [0, 0, 0]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::controller::{Buttons, PadFrame, Stick};

    /// The panels' cursors: the stick counts from its dead zone on, by what it is past it; within it the direction
    /// buttons stand in at 45 their way, and both of a pair held give nothing.
    #[test]
    fn the_cursors_stick() {
        let mut w = World::default();
        w.clock.frames = 1;
        let mut read = |buttons: Buttons, x: f32, y: f32| {
            crate::input::read(&mut w, &[PadFrame { buttons, left: Stick { x, y }, analog: true, ..PadFrame::default() }]);
            left_stick(&w)
        };
        assert_eq!(read(Buttons::NONE, 0.0, 0.0), (0, 0));
        assert_eq!(read(Buttons::NONE, 0.49, -0.5), (0, 0));
        assert_eq!(read(Buttons::NONE, 0.5, -0.51), (1, -2));
        assert_eq!(read(Buttons::NONE, 1.0, -1.0), (64, -64));
        assert_eq!(read(Buttons::RIGHT | Buttons::UP, 0.0, 0.0), (45, -45));
        assert_eq!(read(Buttons::LEFT | Buttons::DOWN, 0.0, 0.0), (-45, 45));
        assert_eq!(read(Buttons::LEFT | Buttons::RIGHT, 0.0, 0.0), (0, 0));
        // The stick past its dead zone is read before the buttons, an axis each.
        assert_eq!(read(Buttons::LEFT | Buttons::DOWN, 1.0, 0.0), (64, 45));
    }
}
