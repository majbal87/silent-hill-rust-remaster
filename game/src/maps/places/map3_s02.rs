// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The place map3_s02: the hospital where Alessa goes down the stairs, the vision. Along the hall from (100, -127.2) to
//! (95.2, -140) m the place darkens as Harry nears its end (the light presets' blend, kept from going back down); a sound
//! plays from each end of the way the first time Harry passes. Alessa walks along the cutscene's track while the picture
//! is drawn blurred, the cutscene at four fifths of the speed. Then the darkness becomes complete, the flashlight off and
//! on again.
//!
//! Each event function is a play state's function run once a frame through its steps, as in the other places. The
//! place's values from frame to frame are `State`'s, held in `w.maps`.
//!
//! Facts: Version 2's maps/map3_s02.rs and Version 1's (their maths, branches, order and values), the place's file on
//! the player's disc (its event table's functions, the character kinds, the places the code reads). The rooms' music is
//! the shared rule (`maps::music`, hospital_other).
//!
//! The file's table of event functions, by their place in it: 0 a door jammed, 1 a door locked, 2 nothing (no event of
//! the table calls it), 3 a sound in the dark (none calls it either), 4 the darkness complete, 5 Alessa on the stairs.
//!
//! Removed (the console's): the screen memory the blurred picture was drawn to and cleared, its drawing areas. The blur
//! itself is the game's: the 3D picture laid back over itself a pixel each way, a frame operation of the engine
//! (`scene::Frame::softened`), asked through the game's one blurred picture (`effects::draw_blurred`).

use engine::Services;

use crate::environment::{self, Attachment, Transition};
use crate::events::{self, AnimCommand, FADE_AUTO, FADE_BLACK, FADE_START, Walker, set_story_flag};
use crate::maps::doors;
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::shared::{self, Script, back_to_auto, back_to_play, flag, next_step, q8, q12, set_step, step};
use crate::maps::{self, MapState, harry_in_chunk};
use crate::maths::{self, Vector};
use crate::play::SESSION_CUTSCENE;
use crate::sound::requests;
use crate::{PlayState, World, chars, harry};

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// The sound by the hall's south end heard, by its west end; the darkness complete; Alessa's cutscene over.
const SOUTH_SOUND_HEARD: i32 = 233;
const WEST_SOUND_HEARD: i32 = 234;
const DARKNESS_COMPLETE: i32 = 236;
const ALESSA_SCENE_OVER: i32 = 237;

// ---- Names ----------------------------------------------------------------------------------------------------------

/// Alessa; the first character's place; the event function of her cutscene; the cutscene's file; the sound by the hall's ends.
const ALESSA: i32 = 34;
const FIRST: usize = 0;
const ALESSA_EVENT: i32 = 5;
const TRACK: &str = "cutscenes/DWSTWY";
const SOUND: i32 = 1523;
/// The tracks' names: Alessa's, the light's and the point it shines at.
const ALESSA_TRACK: &[u8] = b"ARISA";
const LIGHT_TRACK: &[u8] = b"LIGHT";
const LIGHT_TARGET_TRACK: &[u8] = b"L_INT";

// ---- The code's own values, read from the place's file --------------------------------------------------------------

/// Where the sounds play: the hall's south end, by its west end.
const SOUTH_END: Vector = [409_600, -4915, -521_011];
const WEST_END: Vector = [285_081, -4915, -566_886];

/// The characters on this place, each kind's update.
const CHARACTERS: &[(i32, chars::Update)] = &[
    (11, chars::Update::Creeper),
    (34, chars::Update::Alessa),
];

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub script: Script,
    /// The light presets' blend (4096ths, 0 to 100).
    pub darkness: i32,
    /// Whether the blend follows Harry along the hall.
    pub darkening: bool,
}

/// The place's name.
pub const NAME: &str = "map3_s02";

/// The place's row in the place table.
pub const PLACE: Place = Place {
    name: NAME,
    start_state: Some(start_map_state),
    init_world_objects: Some(init_world_objects as Hook),
    update_world_objects: Some(update_world_objects as Hook),
    light_value: Some(light_value),
    event: Some(event),
    waits_for_loads: Some(shared::waits_for_loads),
    resume: Some(shared::resume),
    characters: CHARACTERS,
    ..NONE
};

/// The place's state as its file is read.
fn start_map_state() -> MapState {
    MapState::Map3S02(Box::default())
}

/// The place's state.
fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map3S02(_)) {
        w.maps = MapState::Map3S02(Box::default());
    }
    match &mut w.maps {
        MapState::Map3S02(state) => state,
        _ => unreachable!(),
    }
}

/// The value driving the light's transition: the darkness.
fn light_value(w: &World) -> i32 {
    match &w.maps {
        MapState::Map3S02(state) => state.darkness,
        _ => 0,
    }
}

/// The place's event function `index` (its place in the file's list).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => doors::jammed(w, s),
        1 => doors::locked(w, s),
        3 => sound_in_the_dark(w, s),
        4 => darkness_falls(w, s),
        ALESSA_EVENT => alessa_on_the_stairs(w, s),
        _ => {}
    }
}

fn fade(w: &mut World, command: u32, out: bool, speed: i32) {
    events::screen_fade(w, command, out, FADE_BLACK, speed, false);
}

/// The darkness complete: Harry frozen, the blend at 100, the screen faded out; then presets 7 and 4 at once, the blend
/// no longer following Harry, the flashlight off, and the picture back in; 0.6 s later the flashlight on again, Harry free.
pub fn darkness_falls(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    match now {
        0 => {
            harry::freeze(w, s);
            st(w).darkness = q12(100.0);
            crate::fade::fade_in_default_speed(w);
            next_step(w);
        }
        1 => {
            environment::set_presets(w, 7, 4);
            st(w).darkening = false;
            w.environment.flashlight_off(&mut w.save.item_toggles);
            fade(w, FADE_START, false, 0);
            next_step(w);
        }
        2 => events::wait(w, q12(0.6), false),
        _ => {
            if now == 3 {
                w.environment.flashlight_on(&mut w.save.item_toggles);
                next_step(w);
            }
            back_to_play(w, s, 0);
            set_story_flag(w, DARKNESS_COMPLETE);
        }
    }
}

/// Alessa on the stairs. Every frame the cutscene runs at four fifths of the frame time and the picture is drawn
/// blurred. Step 0: Harry frozen, the game saved, the borders up, the track read, Alessa comes (80, 100 m); the light off
/// any bone at 0.7, Harry hidden, the lens flare off, presets 16; the timeline at 0. Then Alessa's state 2 as the picture
/// fades in over 1 s, the timeline to 60 at 12 a second; on to 75 as the picture fades out over 1 s. From steps 1 to 3
/// the skip button goes to a fade out at once. At the end Harry is shown and free, the lens flare and the flashlight's
/// light back at 1.0, the borders down, the scene over, the camera back to automatic; presets 2, and presets 7 fading by
/// the blend from 0 to 100. While the timeline runs Alessa, the camera and the light follow the track, the light
/// pointing at its target.
pub fn alessa_on_the_stairs(w: &mut World, s: &mut Services<'_>) {
    w.clock.delta_time = w.clock.delta_time.wrapping_mul(4) / 5;
    // The picture drawn blurred, asked every time the scene's function runs (Version 1's maps/map3_s02.rs:138).
    crate::effects::draw_blurred(w);
    if step(w) > 0 && step(w) < 4 && shared::skip_pressed(w) {
        set_step(w, 4);
    }
    let now = step(w);
    match now {
        0 => {
            harry::freeze(w, s);
            crate::saves::autosave(w);
            crate::fade::fade_in_default_speed(w);
            w.events.borders.step = events::BORDERS_SHOWN;
            w.play.session_flags |= SESSION_CUTSCENE;
            shared::read_track(w, s, TRACK);
            shared::wait_then(w, s, track_read);
            return;
        }
        1 | 2 => {
            if now == 1 {
                events::animate(w, AnimCommand::SetState, Walker::Character(FIRST), 2, false);
                fade(w, FADE_START, false, q12(1.0));
                next_step(w);
            }
            advance(w, q12(60.0), false, true);
        }
        3 => {
            fade(w, FADE_AUTO, true, q12(1.0));
            advance(w, q12(75.0), true, false);
        }
        4 => fade(w, FADE_AUTO, true, 0),
        _ => {
            back_to_play(w, s, 0);
            w.harry.anim.visible = true;
            w.environment.flare_off = false;
            w.environment.attachment = Attachment::on_chest();
            w.environment.attachment.strength = q12(1.0) as i16;
            w.events.borders.step = 0;
            set_story_flag(w, ALESSA_SCENE_OVER);
            back_to_auto(w, true);
            shared::script(w).time = -1;
            environment::set_presets(w, 2, 2);
            w.environment.change_presets(&w.data.tables3d.light, 7, 7, Some(Transition { from: 0, to: q12(100.0) }));
        }
    }
    place_by_track(w);
}

/// The timeline at 12 keyframes a second up to `end`.
fn advance(w: &mut World, end: i32, clamp: bool, then_next: bool) {
    let time = shared::script(w).time;
    let time = events::advance_cutscene_timer(w, time, q12(12.0), 0, end, clamp, then_next);
    shared::script(w).time = time;
}

/// The track in: Alessa comes, the light off any bone at 0.7, Harry hidden, no lens flare, presets 16.
fn track_read(w: &mut World, _s: &mut Services<'_>) {
    chars::spawn(w, ALESSA, 0, q12(80.0), q12(100.0), 0, 3);
    let light = &mut w.environment.attachment;
    light.bone = None;
    light.turn_bone = None;
    light.strength = q12(0.7) as i16;
    w.harry.anim.visible = false;
    w.environment.flare_off = true;
    environment::set_presets(w, 16, 16);
    shared::script(w).time = 0;
    next_step(w);
    place_by_track(w);
}

/// While the timeline runs: Alessa on the track, the camera along it, the light on its own and pointing at its target.
fn place_by_track(w: &mut World) {
    let time = shared::script(w).time;
    if time < 0 {
        return;
    }
    shared::place_first(w, ALESSA_TRACK, time);
    shared::camera_along_track(w, time);
    let (light_at, _) = shared::on_track(w, LIGHT_TRACK, time);
    w.environment.attachment.place = light_at;
    let (target, _) = shared::on_track(w, LIGHT_TARGET_TRACK, time);
    shared::aim_light_at(w, target);
}

/// Harry stops, the screen fades out (default speed); after 1 s the sound at the hall's south end, and in the same frame
/// (the game's last steps fall through) control back. No event of the place's table calls it.
pub fn sound_in_the_dark(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    match now {
        0 => {
            harry::freeze(w, s);
            crate::fade::fade_in_default_speed(w);
            next_step(w);
        }
        1 | 2 => {
            if now == 1 {
                fade(w, FADE_START, false, 0);
                next_step(w);
            }
            events::wait(w, q12(1.0), false);
        }
        _ => {
            if now == 3 {
                requests::play_at(w, s, SOUND, SOUTH_END, q8(0.5), 0);
                next_step(w);
            }
            if now == 3 || now == 4 {
                events::wait(w, q12(0.3), false);
            }
            back_to_play(w, s, 0);
        }
    }
}

// ---- World objects --------------------------------------------------------------------------------------------------

/// The blend follows Harry along the hall.
pub fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    st(w).darkening = true;
}

/// Each frame, by the 40 m chunk Harry is in, while the blend follows him: at least 10 in chunk (4, -4), at least 25 plus
/// 24 times how near he is to the hall's north end in chunk (3, -4). In chunk (3, -4) the sound at the hall's south end
/// once he is north of z -129 m; in chunk (2, -4) the sound by its west end once he is west of x 67 m.
pub fn update_world_objects(w: &mut World, s: &mut Services<'_>) {
    let [x, _, z] = w.harry.position;
    if st(w).darkening && harry_in_chunk(x, 4) && harry_in_chunk(z, -4) {
        let state = st(w);
        state.darkness = state.darkness.max(q12(10.0));
    }
    if harry_in_chunk(x, 3) && harry_in_chunk(z, -4) {
        if st(w).darkening {
            let level = maths::mul_fixed(nearness_along_hall(w), q12(24.0)).wrapping_add(q12(25.0));
            let state = st(w);
            if state.darkness <= level {
                state.darkness = level;
            }
        }
        if !flag(w, SOUTH_SOUND_HEARD) && z < q12(-129.0) {
            set_story_flag(w, SOUTH_SOUND_HEARD);
            requests::play_at(w, s, SOUND, SOUTH_END, q8(0.5), 0);
        }
    }
    if harry_in_chunk(x, 2) && harry_in_chunk(z, -4) && !flag(w, WEST_SOUND_HEARD) && x < q12(67.0) {
        set_story_flag(w, WEST_SOUND_HEARD);
        requests::play_at(w, s, SOUND, WEST_END, q8(0.5), 0);
    }
}

/// How near Harry is to the hall's north end, (95.2, -140) m, along the hall towards its south end (4.8 m east and 12.8 m
/// south of it): his place's distance from the north end times the cosine of its angle off the hall, over the hall's
/// length; 1.0 at the north end down to 0 at the south end and beyond, 1.0 behind the north end.
fn nearness_along_hall(w: &World) -> i32 {
    let x = w.harry.position[0].wrapping_sub(q12(95.2));
    let z = w.harry.position[2].wrapping_add(q12(140.0));
    let heading = maths::atan2(x, z);
    let hall = maths::atan2(q12(4.8) + 1, q12(12.8) + 1);
    let off_hall = maths::wrap_signed(heading.wrapping_sub(hall) as i16 as i32);
    let cosine = maths::cos(&w.data, off_hall);
    let distance = maps::distance_q6(x, z);
    let along = cosine.wrapping_mul(distance) >> 12;
    // The hall's length: the square root of its squared 64ths.
    let length = (maths::sqrt(0xBAC52) as i32) << 6;
    let fraction = (along << 12) / length;
    if fraction < 0 {
        return q12(1.0);
    }
    q12(1.0) - fraction.min(q12(1.0))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::with_services;
    use crate::events::testing::{map0_s00, world};
    use crate::records::maps::Map;

    fn place_world() -> World {
        let mut w = world(Map { name: NAME.into(), ..map0_s00() });
        w.map.name = NAME.into();
        crate::maps::start_state(&mut w);
        w
    }

    /// How near along the hall: 1 at its north end and behind it, none at its south end and beyond.
    #[test]
    fn nearness_along_the_hall() {
        let mut w = place_world();
        w.harry.position = [q12(95.2), 0, q12(-140.0)];
        assert_eq!(nearness_along_hall(&w), q12(1.0));
        w.harry.position = [q12(90.0), 0, q12(-145.0)];
        assert_eq!(nearness_along_hall(&w), q12(1.0));
        w.harry.position = [q12(100.0), 0, q12(-127.2)];
        assert!(nearness_along_hall(&w) < 16);
        w.harry.position = [q12(102.0), 0, q12(-120.0)];
        assert_eq!(nearness_along_hall(&w), 0);
    }

    /// The darkness follows Harry along the hall and never goes back down; the light's value is it.
    #[test]
    fn the_darkness_only_grows() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = place_world();
            init_world_objects(&mut w, s);
            w.harry.position = [q12(97.0), 0, q12(-135.0)];
            update_world_objects(&mut w, s);
            let there = st(&mut w).darkness;
            assert!(there > q12(25.0) && there < q12(49.0));
            assert_eq!(crate::maps::light_value(&w), there);
            w.harry.position = [q12(100.0), 0, q12(-127.5)];
            update_world_objects(&mut w, s);
            assert_eq!(st(&mut w).darkness, there);
            // In the chunk beyond: at least 10.
            st(&mut w).darkness = 0;
            w.harry.position = [q12(130.0), 0, q12(-130.0)];
            update_world_objects(&mut w, s);
            assert_eq!(st(&mut w).darkness, q12(10.0));
        });
    }

    /// The picture blurred on every step Alessa's scene runs, and on no other.
    #[test]
    fn blurred_while_alessas_scene_runs() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = place_world();
            w.clock.ticks = 3;
            alessa_on_the_stairs(&mut w, s);
            assert_eq!(w.effects.blurred, Some(3));
        });
    }

    /// The end of Alessa's cutscene: Harry shown, the flashlight's light back on him, presets 7 by the darkness, the flag.
    #[test]
    fn the_end_of_alessas_scene() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = place_world();
            w.harry.anim.visible = false;
            w.environment.flare_off = true;
            w.states.play_steps[0] = 5;
            w.states.play_state = PlayState::EventCall;
            alessa_on_the_stairs(&mut w, s);
            assert!(w.harry.anim.visible && !w.environment.flare_off);
            assert!(w.save.story_flag(ALESSA_SCENE_OVER));
            assert_eq!(w.states.play_state, PlayState::Gameplay);
            assert_eq!(w.environment.transition, Some(Transition { from: 0, to: q12(100.0) }));
        });
    }
}
