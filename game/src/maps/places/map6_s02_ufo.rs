// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The UFO ending (map6_s02's event functions 5 and 6): the lighthouse's five full-screen pictures, Harry beamed up, the
//! staff roll over the last picture, and the game counted cleared with the UFO ending. Flag 469 (the Channeling Stone used
//! at every place) brings it on; flag 588 (the ending over) runs what follows.
//!
//! Facts: Version 1's and Version 2's maps/map6_s02.rs (`ufo_ending`, `after_ufo_ending`), the part table from the place's
//! file.
//!
//! Who decided what: the steps, times, flags, sounds and the parts' places, the game's. The console's, removed: the texture
//! pages the pictures were split across (each part is a rectangle of its picture, a texel place in its 320 x 240 file), the
//! draw order slots (drawn in the game's order at the front of the 3D picture).

use engine::Services;
use engine::draw2d::{Blend, Draw, DrawKind, Point, Rect, Shape, TexId, Tint};

use crate::events::{self, FADE_AUTO, FADE_BLACK, FADE_START, set_story_flag};
use crate::fade::{PICTURE_LAYER, at};
use crate::maps::places::map7_s03::endings;
use crate::screens::credits;
use crate::sound::requests;
use crate::{PlayState, World, fade, harry, input};

const fn q12(x: f32) -> i32 {
    (x * 4096.0) as i32
}

const UFO_MUSIC: i32 = 41;
const RESULTS_MUSIC: i32 = 5;
const STAFF_ROLL_MUSIC: i32 = 4658;
const UFO_SOUND: i32 = 1612;
const UFO_HUM: u16 = 1613;
const UFO_VOICE: i32 = 4661;
const STONE_HUM: i32 = 1467;
/// The flags: Harry beamed up, the UFO leaving, the ending over.
const BEAMED_UP: i32 = 418;
const UFO_LEAVING: i32 = 419;
const UFO_ENDING_OVER: i32 = 588;
/// The UFO ending's bit.
const UFO_ENDING: i32 = 1 << 4;
/// The screen faded out (the fade's step).
const FADED_OUT: i32 = 5;
const FADE_RESET: i32 = 0;
const FADE_NONE: i32 = 1;
/// The picture files of the five pictures, by the game's numbers 1985 + n: the UFO's.
const fn ufo_file(n: i32) -> i32 {
    1984 + n
}
/// The kind of draw.
const KIND: DrawKind = DrawKind(74);
/// Parts of the fifth picture: where it goes on the screen, its size and its top-left texel.
const PARTS: [(i32, i32, i32, i32, i32, i32); 5] =
    [(-8, -39, 128, 64, 0, 112), (-8, -39, 128, 64, 0, 176), (2, -32, 32, 32, 32, 80), (2, -32, 32, 32, 0, 80), (-80, 8, 160, 32, 32, 80)];

/// The UFO ending's values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct Ufo {
    pictures: [Option<u32>; 5],
    shake: [i8; 2],
    time: i32,
    hum: u8,
    flicker: i16,
    roll_on: bool,
    /// The last picture and the staff roll's file asked for, their read awaited.
    roll_asked: bool,
}

fn st(w: &mut World) -> &mut Ufo {
    &mut w.effects.ending.ufo
}

fn step(w: &World) -> i32 {
    w.states.play_steps[0]
}

fn next(w: &mut World) {
    crate::next_play_step(w);
}

/// A picture read (of the file `file`) into place `place`.
fn read_picture(w: &mut World, s: &mut Services<'_>, place: usize, file: i32) {
    let name = w.data.record_name(file);
    let read = w.files.request_picture(s.loads, &name);
    st(w).pictures[place] = Some(read);
}

/// The ending's first two pictures, asked as the stone's scene says "That light!?" (the game reads them there, ahead of
/// the ending: its files 1 and 6 into places 0 and 1).
pub fn ask_first_pictures(w: &mut World, s: &mut Services<'_>) {
    read_picture(w, s, 0, ufo_file(1));
    read_picture(w, s, 1, ufo_file(6));
}

/// The picture of place `place`.
fn tex(w: &World, place: usize) -> Option<TexId> {
    w.effects.ending.ufo.pictures[place].and_then(|n| w.files.picture(n))
}

/// A rectangle of a picture drawn at the given screen rectangle (from the screen's centre) at its own brightness. The
/// game draws each as a tinted quad (its tint 128), the whole pictures too (gfx/display.rs `draw_picture_quads`), so
/// each is dithered (events::Drawn::Quads).
fn draw_part(w: &World, s: &mut Services<'_>, tex: TexId, src: Rect, x: i32, y: i32, width: i32, height: i32) {
    let _ = w;
    let canvas = &mut *s.canvas;
    let dst: [Point; 4] = [at(canvas, x, y), at(canvas, x + width, y), at(canvas, x, y + height), at(canvas, x + width, y + height)];
    canvas.add(Draw { layer: PICTURE_LAYER, blend: Blend::Opaque, dither: true, kind: KIND, shape: Shape::Picture { tex, src, dst, tint: Tint { r: 1.0, g: 1.0, b: 1.0 } } });
}

/// A picture drawn whole (320 x 240 from the screen's centre); the music paused.
fn draw_whole(w: &mut World, s: &mut Services<'_>, place: usize) {
    w.sound.requests.music_flags |= crate::play::MUSIC_PAUSE;
    if let Some(tex) = tex(w, place) {
        draw_part(w, s, tex, Rect { x: 0, y: 0, width: 320, height: 240 }, -160, -120, 320, 240);
    }
}

/// Part `part` of the fifth picture; part 4 moved by the shake and from its texture page's 128th column.
fn picture_part(w: &mut World, s: &mut Services<'_>, part: usize) {
    let Some(picture) = tex(w, 4) else { return };
    let (x, y, width, height, u, v) = PARTS[part];
    let [dx, dy] = if part == 4 { w.effects.ending.ufo.shake } else { [0; 2] };
    let u = if part == 4 { u + 128 } else { u };
    draw_part(w, s, picture, Rect { x: u, y: v, width, height }, x + dx as i32, y + dy as i32, width, height);
}

/// The fifth picture's opening at `time`: two halves of its first two pages growing from the middle, moved by the shake.
fn draw_opening(w: &mut World, s: &mut Services<'_>, time: i32) {
    let Some(picture) = tex(w, 4) else { return };
    let [dx, dy] = w.effects.ending.ufo.shake.map(|v| v as i32);
    let mul = |a: i32, b: i32| ((a as i64 * b as i64) >> 12) as i32;
    let top = dy + (mul(time, 76) - 88);
    let bottom = dy - 8;
    for i in 0..2 {
        let (left, right, u, width) = if i == 0 {
            (dx + (mul(time, 167) - 160), dx + 18, 0, 0xB2)
        } else {
            (dx + 18, dx - (mul(time, 135) - 160), 128 + 50, 142)
        };
        draw_part(w, s, picture, Rect { x: u, y: 0, width, height: 80 }, left, top, right - left, bottom - top);
    }
}

/// The picture's shake: at rest, one frame in 256 it moves by -8 to 7 pixels each way; moved, one frame in 32 it comes back.
fn shake(w: &mut World) {
    let [x, y] = st(w).shake;
    if x == 0 && y == 0 {
        if w.random.next_15_bits() % 0x100 == 0 {
            let a = ((w.random.next_15_bits() as u32 % 16) as i32 - 8) as i8;
            let b = ((w.random.next_15_bits() as u32 % 16) as i32 - 8) as i8;
            st(w).shake = [a, b];
        }
    } else if w.random.next_15_bits() % 0x20 == 0 {
        st(w).shake = [0, 0];
    }
}

/// The first or second picture, by the half second of the scene's time; the hum rising or falling.
fn draw_blinking(w: &mut World, s: &mut Services<'_>) {
    let dt = w.clock.delta_time;
    st(w).time = st(w).time.wrapping_add(dt);
    let second = st(w).time % q12(1.0) > q12(0.5);
    draw_whole(w, s, second as usize);
}

fn hum(w: &mut World, s: &mut Services<'_>, down: bool) {
    let level = st(w).hum as i32;
    let level = if down { (level - 3).max(0) } else { (level + 3).min(255) };
    st(w).hum = level as u8;
    requests::update_playing(w, s, UFO_HUM, 0, level as u8, 0);
}

/// The place's event function `index`; false when it is not one of the UFO ending's.
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) -> bool {
    match index {
        5 => ufo_ending(w, s),
        6 => after_ufo_ending(w, s),
        _ => return false,
    }
    true
}

/// The UFO ending.
fn ufo_ending(w: &mut World, s: &mut Services<'_>) {
    w.sound.requests.music_flags |= crate::play::MUSIC_PAUSE;
    ufo_step(w, s);
    let vblanks = w.clock.frames;
    w.credits.roll_time = w.credits.roll_time.wrapping_add(vblanks as i32);
    let mut roll_shown = false;
    if st(w).roll_on {
        roll_shown = credits::draw_ufo_roll(w, s);
        if roll_shown {
            picture_part(w, s, 4);
            shake(w);
        }
    }
    if step(w) >= 25 {
        if !requests::idle(w) || !roll_shown {
            st(w).time = 0;
            return;
        }
        match w.fade.status {
            FADE_RESET | FADE_NONE => {
                let dt = w.clock.delta_time;
                st(w).time = st(w).time.wrapping_add(dt);
                if st(w).time >= q12(4.0) {
                    fade::start_fade_out(w);
                }
            }
            FADED_OUT => {
                set_story_flag(w, UFO_ENDING_OVER);
                crate::set_play_state(w, PlayState::Gameplay);
            }
            _ => {}
        }
    }
}

/// The ending's step of this frame. A wait for the voice or the music leaves the step only: the staff roll's clock
/// and what follows the steps still run that frame.
fn ufo_step(w: &mut World, s: &mut Services<'_>) {
    let n = step(w);
    match n {
        0 => {
            st(w).roll_on = false;
            requests::crossfade_to(w, s, UFO_MUSIC);
        }
        1 | 2 => {
            if n == 1 {
                requests::stop(w, s, STONE_HUM);
                crate::chars::clear(w);
                read_picture(w, s, 2, ufo_file(2));
                read_picture(w, s, 3, ufo_file(3));
                read_picture(w, s, 4, ufo_file(7));
                events::screen_fade(w, FADE_START, false, 1, q12(0.5), false);
                *st(w) = Ufo { pictures: st(w).pictures, hum: 0xFF, ..Ufo::default() };
                requests::request(w, s, UFO_HUM as i32);
                next(w);
            }
            events::wait(w, q12(5.0), false);
            draw_blinking(w, s);
            hum(w, s, true);
        }
        3 => {
            events::screen_fade(w, FADE_AUTO, true, 0, q12(0.5), false);
            draw_blinking(w, s);
            hum(w, s, false);
        }
        4 | 5 => {
            if n == 4 {
                read_picture(w, s, 0, ufo_file(4));
                requests::stop(w, s, UFO_HUM as i32);
                requests::request(w, s, UFO_SOUND);
                requests::seek_voice_line(w, UFO_VOICE);
                next(w);
            }
            events::wait(w, q12(2.5), false);
        }
        6..=8 => {
            if n == 6 {
                requests::request(w, s, UFO_VOICE);
                next(w);
            }
            if n <= 7 {
                if requests::idle(w) {
                    return;
                }
                next(w);
            }
            events::wait(w, q12(1.0), false);
        }
        9..=11 => {
            if n == 9 {
                events::screen_fade(w, FADE_START, false, FADE_BLACK, q12(2.0), false);
                set_story_flag(w, BEAMED_UP);
                next(w);
            }
            if step(w) == 10 {
                events::wait(w, q12(6.5), false);
            } else {
                events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, q12(2.0), false);
            }
            events::draw_map_message(w, s, 18);
            draw_whole(w, s, 2);
        }
        12 => events::wait(w, q12(1.8), false),
        13..=15 => {
            if n == 13 {
                events::screen_fade(w, FADE_START, false, FADE_BLACK, q12(2.0), false);
                st(w).time = 0;
                next(w);
            }
            if step(w) == 14 {
                events::wait(w, q12(4.2), false);
            } else {
                events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, q12(2.0), false);
            }
            draw_whole(w, s, 3);
            let dt = w.clock.delta_time;
            st(w).time = st(w).time.wrapping_add(dt);
            let part = if st(w).time % q12(0.2) > q12(0.1) { 0 } else { 1 };
            picture_part(w, s, part);
            crate::input::feel::because(w, crate::input::feel::Cause::Ending); // the controller feel's note
            input::start_pattern(w, 10);
        }
        16..=21 => {
            if n == 16 {
                if !requests::idle(w) {
                    return;
                }
                next(w);
            }
            if n <= 17 {
                // The last picture and the staff roll's file are read before the roll's music is asked for: the game
                // waits here for both, and nothing is read while the music streams.
                if !st(w).roll_asked {
                    st(w).roll_asked = true;
                    read_picture(w, s, 1, ufo_file(5));
                    credits::load_roll(w, s);
                }
                if !crate::files::wait_until_empty(w, s) {
                    return;
                }
                st(w).roll_asked = false;
                requests::request(w, s, STAFF_ROLL_MUSIC);
                next(w);
            }
            if n <= 18 {
                if requests::idle(w) {
                    return;
                }
                next(w);
            }
            if n <= 19 {
                events::screen_fade(w, FADE_START, false, FADE_BLACK, q12(2.0), false);
                next(w);
            }
            if step(w) == 20 {
                events::wait(w, q12(4.0), false);
            } else {
                events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, q12(2.0), false);
            }
            draw_whole(w, s, 0);
        }
        22 => events::wait(w, q12(3.8), false),
        23 | 24 => {
            if n == 23 {
                events::screen_fade(w, FADE_START, false, FADE_BLACK, q12(2.0), false);
                st(w).time = 0;
                next(w);
            }
            draw_whole(w, s, 1);
            let seconds = st(w).time >> 12;
            match seconds {
                0..=3 => {
                    let time = st(w).time >> 2;
                    draw_opening(w, s, time);
                }
                4..=6 => {
                    if seconds == 6 {
                        set_story_flag(w, UFO_LEAVING);
                    }
                    picture_part(w, s, 2);
                }
                7..=13 => picture_part(w, s, 3),
                _ => {
                    credits::prepare_ufo_roll(w, s);
                    st(w).roll_on = true;
                    st(w).time = 0;
                    next(w);
                    picture_part(w, s, 3);
                }
            }
            let dt = w.clock.delta_time;
            st(w).time = st(w).time.wrapping_add(dt);
            shake(w);
        }
        _ => {
            draw_whole(w, s, 1);
            let dt = w.clock.delta_time as i16;
            if st(w).flicker >= 0 {
                st(w).flicker = st(w).flicker.wrapping_sub(dt);
                if st(w).flicker < 0 {
                    st(w).flicker = (-w.random.next_15_bits() % q12(0.4)) as i16;
                } else {
                    picture_part(w, s, 3);
                }
            } else {
                st(w).flicker = st(w).flicker.wrapping_add(dt);
                if st(w).flicker >= 0 {
                    st(w).flicker = (w.random.next_15_bits() % (q12(3.4) - 1 - q12(1.0) + 1) + q12(1.0)) as i16;
                } else {
                    picture_part(w, s, 2);
                }
            }
            shake(w);
        }
    }
}

/// After the UFO ending (the screen held faded out): Harry frozen, the results' music, the game counted cleared with the UFO
/// ending, the save's place Next Fear; then the results.
fn after_ufo_ending(w: &mut World, s: &mut Services<'_>) {
    w.fade.status = FADED_OUT;
    match step(w) {
        0 => {
            harry::freeze(w, s);
            harry::lock_animation(w);
            next(w);
        }
        1 => requests::crossfade_to(w, s, RESULTS_MUSIC),
        2 => {
            endings::record_cleared(w, UFO_ENDING);
            crate::set_play_state(w, PlayState::StatusMenu);
        }
        _ => {}
    }
}
