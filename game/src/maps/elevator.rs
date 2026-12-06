// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The elevator's event: one rule for the six places that have one (facts: Version 2's maps/elevator.rs and Version 1's;
//! each copy's numbers read from its place's file). Its panel of buttons in a picture, the ride and the doors. What
//! differs between the copies is data (`Building`): the floors' flags, how many buttons, the picture, where Harry stands
//! after the ride, the sounds' places, and what the last step puts back.

use engine::Services;

use crate::events::{self, FADE_AUTO, FADE_BLACK, FADE_START, FADE_WAIT, PictureCommand};
use crate::maps::shared::{self, back_to_play, deg, flag, next_step, q8, q12, script, set_step, step};
use crate::maths::{self, Vector};
use crate::environment::Attachment;
use crate::sound::requests;
use crate::{World, harry, maps};

/// The floors' flags, from the bottom: the floor the elevator was called from (212 on), the floor chosen (216 on), the
/// first hospital's special floor.
const CALLED_FROM: i32 = 212;
const CHOSEN: i32 = 216;
const SPECIAL_FLOOR: i32 = 224;
/// The map marks of the second floor's operating preparation room and middle corridor in the other world: both seen,
/// the first copy's panel shows its second picture and its special button works.
const MARK_PREP_ROOM: i32 = 1552;
const MARK_CORRIDOR: i32 = 1558;

/// The doors closing, the car's hum, a button, the doors opening, the car stopping.
const DOORS_CLOSE: i32 = 1498;
const HUM: i32 = 1499;
const BUTTON: i32 = 1500;
const DOORS_OPEN: i32 = 1501;
const STOPS: i32 = 1502;

/// The door halves of the car.
pub const DOORS: usize = 6;

/// What differs between the copies.
pub struct Building {
    /// The hospital's first copy (map3_s01): its marked panel, its special floor, a click after acting.
    pub first: bool,
    pub nowhere: bool,
    /// The panel's picture (the first copy's second, once its marks are seen).
    pub panel: i32,
    pub panel_marked: Option<i32>,
    /// The buttons' places on the picture (x, y bytes), one a button.
    pub buttons: &'static [(u8, u8)],
    pub special: i32,
    /// Button `i` is dead on the floor flagged `dead_after + i`.
    pub dead_after: i32,
    /// Button `i` chooses the floor flagged `chosen_before + i`.
    pub chosen_before: i32,
    pub harry_at: (i16, i32, i32),
    pub car_at: Vector,
    pub doors_at: Vector,
    /// Where the doors are heard to open at the end of a ride (the first copy's own place).
    pub doors_open_at: Vector,
    pub doors_closed_z: i32,
}

/// The car's panel and doors as they stand.
#[derive(Clone, Copy, Debug, Default)]
pub struct Car {
    pub cursor_x: i32,
    pub cursor_y: i32,
    pub floor: i8,
    pub door_speeds: (i16, i16),
    /// The door halves' places along z (the place's own objects draw them).
    pub door_z: [i32; DOORS],
}

/// The first hospital (map3_s01).
pub const FIRST_HOSPITAL: Building = Building {
    first: true,
    nowhere: false,
    panel: 1840,
    panel_marked: Some(1841),
    buttons: &[(122, 60), (150, 198), (150, 170), (150, 143), (150, 115), (150, 88), (170, 60)],
    special: 5,
    dead_after: CALLED_FROM - 1,
    chosen_before: CHOSEN - 1,
    harry_at: (deg(-112.5), q12(58.6), q12(19.4)),
    car_at: [242073, -8192, 78233],
    doors_at: [234291, -4096, 78233],
    doors_open_at: [234291, -8192, 78233],
    doors_closed_z: 0,
};

/// The hospital's copies (map3_s03, map3_s04, map3_s05).
pub const HOSPITAL: Building = Building {
    first: false,
    nowhere: false,
    panel: 1843,
    panel_marked: None,
    buttons: &[(122, 60), (150, 198), (150, 170), (150, 143), (150, 115), (178, 60)],
    special: 5,
    dead_after: CALLED_FROM - 1,
    chosen_before: CHOSEN - 1,
    harry_at: (deg(-135.0), q12(18.2), q12(59.7)),
    car_at: [78233, -8192, 242073],
    doors_at: [70451, -4096, 242073],
    doors_open_at: [70451, -4096, 242073],
    doors_closed_z: 0,
};

/// Nowhere's copies (map7_s01, map7_s02).
pub const NOWHERE: Building = Building {
    first: false,
    nowhere: true,
    panel: 1842,
    panel_marked: None,
    buttons: &[(122, 60), (150, 170), (150, 143), (150, 115), (178, 60)],
    special: 4,
    dead_after: CALLED_FROM,
    chosen_before: CHOSEN,
    harry_at: (deg(-90.0), q12(-101.9), q12(-60.3)),
    car_at: [-412057, -8192, -249446],
    doors_at: [-413286, -8192, -249446],
    doors_open_at: [-413286, -8192, -249446],
    doors_closed_z: q12(-60.9),
};

fn marks_seen(w: &World) -> bool {
    flag(w, MARK_PREP_ROOM) && flag(w, MARK_CORRIDOR)
}

/// The button of `controls` pressed this frame.
fn button(w: &World, controls: usize) -> bool {
    w.input.pads.first().is_some_and(|p| p.pressed.any(w.options.controls[controls]))
}

/// The elevator's panel: the picture fades in with the cursor on the floor the elevator was called from; the cursor
/// moves by the left stick, enter presses the button under it, cancel leaves. A floor's button closes the doors, the
/// car hums as it rides 0.75 seconds a floor, stops, and the doors open on the new floor with Harry put inside; button
/// 0 opens the doors where the car is. The skip button jumps to the end once the ride started.
pub fn run(w: &mut World, s: &mut Services<'_>, building: &Building) {
    let now = step(w);
    if (9..17).contains(&now) && shared::skip_pressed(w) {
        set_step(w, 17);
    }
    let now = step(w);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                events::screen_fade(w, FADE_START, true, FADE_BLACK, 0, false);
                let car = &mut script(w).elevator;
                car.cursor_y = 0;
                car.cursor_x = 0;
                for i in 0..8 {
                    maps::clear_story_flag(w, CHOSEN + i);
                }
                let called_from = if building.nowhere { CALLED_FROM + 1 } else { CALLED_FROM };
                for i in 0..4 {
                    if flag(w, called_from + i) {
                        let y = building.buttons.get((i + 1) as usize).map_or(0, |b| b.1 as i32);
                        let car = &mut script(w).elevator;
                        car.cursor_y = (y - 110) << 12;
                        car.floor = i as i8;
                    }
                }
                next_step(w);
            }
            let panel = match building.panel_marked {
                Some(marked) if marks_seen(w) => marked,
                _ => building.panel,
            };
            events::picture(w, s, PictureCommand::Auto, panel, false);
        }
        2 => events::screen_fade(w, FADE_WAIT, true, FADE_BLACK, 0, false),
        3 => {
            events::draw_picture(w, s);
            events::screen_fade(w, FADE_AUTO, false, FADE_BLACK, 0, false);
        }
        4 => {
            events::draw_picture(w, s);
            let (x, y) = shared::left_stick(w);
            let car = &mut script(w).elevator;
            car.cursor_x = car.cursor_x.wrapping_add(shared::cursor_step(x)).clamp(q12(-70.0), q12(68.0));
            car.cursor_y = car.cursor_y.wrapping_add(shared::cursor_step(y)).clamp(q12(-110.0), q12(110.0));
            let (cx, cy) = ((car.cursor_x >> 12) + 8, (car.cursor_y >> 12) + 8);
            let raw = w.clock.delta_time_raw;
            w.save.count_play_time(raw);
            shared::draw_panel_cursor(w, s, cx, cy);
            if button(w, 1) {
                set_step(w, 6);
                return;
            }
            if button(w, 0) {
                press_buttons(w, s, building);
            }
        }
        5 => {
            events::draw_picture(w, s);
            for i in 0..4 {
                maps::clear_story_flag(w, CALLED_FROM + i);
            }
            script(w).elevator.door_speeds = (0, 0);
            let (heading, x, z) = building.harry_at;
            w.harry.rotation[1] = heading;
            w.harry.position[0] = x;
            w.harry.position[2] = z;
            set_step(w, 8);
        }
        6 => {
            events::draw_picture(w, s);
            events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, 0, false);
        }
        7 => {
            back_to_play(w, s, 0);
            events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
        }
        8 | 9 => {
            if now == 8 {
                if script(w).elevator.cursor_x != 0 {
                    requests::request(w, s, HUM);
                }
                next_step(w);
            }
            events::draw_picture(w, s);
            if script(w).elevator.cursor_x != 0 {
                let dt = w.clock.delta_time;
                let data = &mut w.states.play_step_data[0];
                *data = data.wrapping_add(dt);
                if *data > q12(1.0) {
                    *data = q12(1.0);
                }
                let loudness = w.states.play_step_data[0] >> 5;
                requests::update_with_falloff(w, s, HUM, building.car_at, loudness, q12(16.0), 0);
                events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, q12(1.0), false);
            } else {
                events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, q12(2.0), false);
            }
        }
        10 => {
            if script(w).elevator.cursor_x != 0 {
                events::screen_fade(w, FADE_AUTO, false, FADE_BLACK, q12(1.0), false);
                requests::update_with_falloff(w, s, HUM, building.car_at, q8(0.5), q12(16.0), 0);
            } else {
                events::screen_fade(w, FADE_AUTO, false, FADE_BLACK, q12(2.0), false);
                // The fade done (the step moved on): the doors open at once.
                if step(w) != 10 {
                    requests::play_at(w, s, DOORS_OPEN, building.doors_at, q8(0.5), 0);
                    set_step(w, 14);
                }
            }
        }
        11 => {
            let floor = script(w).elevator.floor as i32;
            if w.states.play_step_data[0] > (floor - 1) * q12(0.75) {
                next_step(w);
            } else {
                let dt = w.clock.delta_time;
                let data = &mut w.states.play_step_data[0];
                *data = data.wrapping_add(dt);
            }
        }
        12 => {
            let loudness = q8(0.5) - (w.states.play_step_data[0] >> 5);
            requests::update_with_falloff(w, s, HUM, building.car_at, loudness, q12(16.0), 0);
            let dt = w.clock.delta_time;
            let data = &mut w.states.play_step_data[0];
            *data = data.wrapping_add(dt);
            if w.states.play_step_data[0] > q12(0.5) {
                let at = if building.nowhere { building.doors_at } else { building.car_at };
                requests::play_at(w, s, DOORS_CLOSE, at, q8(0.5), 0);
                next_step(w);
            }
        }
        13 => {
            let loudness = q8(0.25) - (w.states.play_step_data[0] >> 5);
            requests::update_with_falloff(w, s, HUM, building.car_at, loudness, q12(16.0), 0);
            let dt = w.clock.delta_time;
            let data = &mut w.states.play_step_data[0];
            *data = data.wrapping_add(dt);
            if w.states.play_step_data[0] > q12(0.5) {
                requests::request(w, s, STOPS);
                requests::play_at(w, s, DOORS_OPEN, building.doors_open_at, q8(0.5), 0);
                requests::stop(w, s, HUM);
                next_step(w);
            }
        }
        14 => {
            speed_up(w, 0);
            slide_doors(w, 0, 4, 0);
            events::wait(w, q12(0.3), false);
        }
        15 | 16 => {
            speed_up(w, 0);
            speed_up(w, 1);
            slide_doors(w, 0, 4, 0);
            slide_doors(w, 4, DOORS, 1);
            if step(w) == 15 {
                events::wait(w, q12(0.3), false);
            } else {
                events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, q12(1.5), false);
            }
        }
        17 => events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, 0, false),
        _ => {
            back_to_play(w, s, 0);
            if building.first {
                w.environment.flare_off = false;
                w.environment.attachment = Attachment::on_chest();
                w.environment.attachment.strength = q12(1.0) as i16;
            }
            requests::stop(w, s, HUM);
            requests::stop(w, s, DOORS_OPEN);
            requests::stop(w, s, DOORS_CLOSE);
            if building.nowhere {
                // The six door halves closed again.
                script(w).elevator.door_z = [building.doors_closed_z; DOORS];
            }
        }
    }
}

/// The buttons under the cursor pressed (about 20 pixels square, their places from the picture's corner, 160 by 120 off
/// the centre), each with a click (the first copy clicks after acting, the others before). The last is the special
/// button: in the first copy, with both map marks seen, it rides to the special floor; elsewhere it does nothing. A
/// floor's button, unless the car is on that floor, chooses that floor and the car rides the floors between; button 0
/// chooses the floor the elevator was called from: the doors only open.
fn press_buttons(w: &mut World, s: &mut Services<'_>, b: &Building) {
    for (i, &(bx, by)) in b.buttons.iter().enumerate() {
        let i = i as i32;
        // The cursor is read again for each button: a press sets its x to the ride's 0 or 1.
        let (cursor_x, cursor_y) = (script(w).elevator.cursor_x >> 12, script(w).elevator.cursor_y >> 12);
        if bx as i32 - 160 > cursor_x || (if i == 0 { bx as i32 - 140 } else { bx as i32 - 141 }) < cursor_x {
            continue;
        }
        if by as i32 - 120 > cursor_y || by as i32 - 100 < cursor_y {
            continue;
        }
        if !b.first {
            requests::request(w, s, BUTTON);
        }
        if i == b.special {
            if b.first && marks_seen(w) {
                events::set_story_flag(w, SPECIAL_FLOOR);
                set_step(w, 5);
                requests::request(w, s, BUTTON);
                script(w).elevator.cursor_x = 1;
            }
            continue;
        }
        let live = !(b.first && i == 6) && (i <= 0 || !flag(w, b.dead_after + i));
        if live {
            if i != 0 {
                events::set_story_flag(w, b.chosen_before + i);
                let car = &mut script(w).elevator;
                car.cursor_x = 1;
                car.floor = (car.floor as i32 + 1 - i).abs() as i8;
                set_step(w, 5);
            } else {
                for j in 0..4 {
                    if flag(w, CALLED_FROM + j) {
                        events::set_story_flag(w, CHOSEN + j);
                        break;
                    }
                }
                script(w).elevator.cursor_x = 0;
                set_step(w, 5);
            }
        }
        if b.first {
            requests::request(w, s, BUTTON);
        }
    }
}

/// A door speed (0 the four car halves, 1 the two outer ones) up by 0.8 a second, to 0.35.
fn speed_up(w: &mut World, which: usize) {
    let dt = w.clock.delta_time;
    let car = &mut script(w).elevator;
    let speed = if which == 0 { &mut car.door_speeds.0 } else { &mut car.door_speeds.1 };
    *speed = maths::mul_fixed(dt, q12(0.8)).wrapping_add(*speed as i32).min(q12(0.35)) as i16;
}

/// Door halves `from` to `to` slid along z at the speed `which`, the odd ones one way, the even ones the other.
fn slide_doors(w: &mut World, from: usize, to: usize, which: usize) {
    let dt = w.clock.delta_time;
    let car = &mut script(w).elevator;
    let speed = if which == 0 { car.door_speeds.0 } else { car.door_speeds.1 } as i32;
    for i in from..to {
        let speed = if i & 1 != 0 { speed } else { -speed };
        car.door_z[i] = car.door_z[i].wrapping_add(maths::mul_fixed(dt, speed));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tables as the three kinds' files hold them: the hospital's six buttons, the first copy's seven with its last
    /// dead, Nowhere's five.
    #[test]
    fn the_copies() {
        assert_eq!(FIRST_HOSPITAL.buttons.len(), 7);
        assert_eq!(HOSPITAL.buttons.len(), 6);
        assert_eq!(NOWHERE.buttons.len(), 5);
        assert_eq!(FIRST_HOSPITAL.doors_open_at, [234291, -8192, 78233]);
    }
}
