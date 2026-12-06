// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The loading screen shown while a map is entered: while loading (before step 10) with one chosen, the chosen
//! screen over a fade-in; then the motion blur of the last picture, every frame. Every retail map point picks none or
//! Harry running (the still picture and the stage name are picked by none), so Harry running is the one drawn: on its
//! first frame (its play state still gameplay) Harry is placed (at the arrival on a map change), the camera started
//! beside and behind him looking at his chest, and the loading screen's light put behind him, and the play state moves
//! on by one, out of gameplay until the map is entered; each frame the camera follows him as a map is entered and he
//! is drawn.
//!
//! One difference from the original, the owner's (Nov 22, docs/notes/differences-from-the-original.md): the game asks
//! its motion blur on every frame of the loading screen, Harry running drawn over it, so a trail of his last pictures
//! dies away around him in the dark. Here the steps that draw Harry running ask no blur, so he runs sharp; from step 10,
//! where the game draws nothing but the blur, it is asked as the game asks it, so the last picture of him dies away into
//! the level as before.
//!
//! Facts: the translation's world/enter.rs:266-280 (the loading screen), :490-532 (Harry running),
//! world/loading_screens.rs:1-7 (the screens no map point picks).

use engine::Services;

use crate::anim::{self, AnimInfo, Duration, Playback, Pose};
use crate::environment::Attachment;
use crate::{PlayState, World, camera, chars, effects, environment, maths};

use super::enter;

/// The loading screens a map point picks: Harry running.
pub(crate) const HARRY_RUNNING: u8 = 1;

/// The play state once Harry running has placed Harry: gameplay's number moved on by one (Version 1 the same:
/// reference/v1/native/src/world/enter.rs:540, 567), only the loading screen's own step, with no menu of its own.
const PLACED: PlayState = PlayState::OptionsMenu;

/// The step from which no loading screen is drawn.
const LAST_STEP: i32 = 10;

/// The fade while a loading screen is drawn: fading in (status 7) at 0.8 a second (4.12).
const FADING_IN: i32 = 7;
const FADE_SPEED: i32 = 3276;

/// The motion blur darker every second real frame.
const BLUR_EVERY: i32 = 2;

/// Harry running: the camera's look 0.6 metre up at his chest, then its place 1 metre up, 2 units of the sine and
/// cosine of his heading less a sixteenth of a turn beside and behind him; his run cycle 26 keyframes in; his height.
const LOOK_HEIGHT: i32 = -2457;
const CAMERA_HEIGHT: i32 = -4096;
const CAMERA_TURN: i32 = 256;
const RUN_TIME: i32 = 26 * 4096;
const RUNNING_HEIGHT: i32 = 819;

/// Harry's run cycle on the loading screen (Version 1 plays it as a loop: reference/v1/native/src/world/enter.rs:569,
/// anim/playback.rs:214-218; its numbers the game's data at the place enter.rs:576 names, read from the disc): in a loop, linking to status 0, 8 keyframes a
/// second (32768 in 4096ths), keyframes 26 to 44; its status is set from Harry's on the screen's first frame.
pub(super) const RUN_CYCLE: AnimInfo = AnimInfo {
    playback: Playback::Loop,
    status: 0,
    link_status: 0,
    duration: Duration::Constant(32768),
    start_keyframe: 26,
    end_keyframe: 44,
};

/// The loading screen's light presets: 0 with the flashlight off and on.
const PRESET: i32 = 0;

/// The bones of Harry held still while he runs: none.
const NO_STILL_BONES: u32 = 0;

/// The loading screen's frame (enter.rs:271-280), with no motion blur under Harry running (the owner's: he runs sharp).
pub(super) fn draw(w: &mut World, s: &mut Services<'_>) {
    let screen = w.play.loading_screen;
    if screen != 0 && w.states.steps[0] < LAST_STEP {
        w.fade.status = FADING_IN;
        w.fade.speed = FADE_SPEED;
        if screen == HARRY_RUNNING {
            harry_running(w, s);
            return;
        }
    }
    effects::motion_blur(w, s, BLUR_EVERY);
}

/// Harry running in the spotlight (enter.rs:496-532): on the screen's first frame, its play state still gameplay,
/// Harry placed, then the play state moved on by one (its number 1: the loading screen's own step, kept to its end).
fn harry_running(w: &mut World, s: &mut Services<'_>) {
    if w.states.play_state == PlayState::Gameplay {
        if w.play.process_flags == crate::play::MAP_CHANGE {
            enter::place_harry_at_arrival(w, s);
        }
        camera::start_harry_in_map(w, s);
        let [x, _, z] = w.harry.position;
        let mut target = [x, LOOK_HEIGHT, z];
        w.camera.look_at(target, None, true);
        let heading = w.harry.rotation[1] as i32 - CAMERA_TURN;
        let side = maths::sin(&w.data, heading);
        target[0] = target[0].wrapping_sub(side.wrapping_mul(2));
        let back = maths::cos(&w.data, heading);
        target[1] = CAMERA_HEIGHT;
        target[2] = target[2].wrapping_sub(back.wrapping_mul(2));
        w.camera.move_to(target, None, true);
        w.environment.attachment = Attachment::for_loading_screen();
        environment::set_presets(w, PRESET, PRESET);
        let h = &mut w.harry;
        h.anim.visible = true;
        h.anim.unlocked = true;
        h.anim.time = RUN_TIME;
        h.position[1] = RUNNING_HEIGHT;
        w.map.entering.run_cycle.status = w.harry.anim.status;
        place_root(w);
        w.states.play_state = PLACED;
    }
    play_run_cycle(w);
    camera::follow_harry_entering(w, s);
    environment::environment_update(w);
    chars::draw_harry(w, s, 0);
}

/// Harry's run cycle played for the frame on his bones, from his base animation file (enter.rs:529), once it is in.
fn play_run_cycle(w: &mut World) {
    let Some(file) = w.chars.models.kind(chars::HARRY).and_then(|m| m.anim_file.clone()) else { return };
    let info = w.map.entering.run_cycle;
    let pose = Pose { file: &file, more: &[], harry_still_bones: Some(NO_STILL_BONES), only_bones: None };
    let delta_time = w.clock.delta_time;
    let h = &mut w.harry;
    anim::play(&mut h.anim, &info, &pose, &mut h.bones, delta_time, &mut || 0);
}

/// Harry's root bone placed at his position (16ths) and turned by his rotation.
fn place_root(w: &mut World) {
    let rotation = w.harry.rotation.map(|r| r as i32);
    let matrix = maths::rotation(&w.data, rotation, maths::Order::ZxyInverse);
    let position = w.harry.position;
    if let Some(root) = w.harry.bones.list.first_mut() {
        root.fresh = 0;
        root.local.rotation = matrix;
        root.local.translation = position.map(|p| p >> 4);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use super::*;
    use crate::chars::testing::with_services;
    use crate::play::{MAP_CHANGE, Point};
    use crate::records::tables3d::Preset;
    use crate::{GameData, World};

    fn world() -> World {
        let d = GameData { sine: crate::chars::testing::sine(), ..GameData::default() };
        World::new(Arc::new(d))
    }

    /// With Harry running chosen before step 10: the fade-in set, Harry placed at the arrival on a map change on its
    /// first frame only, at the running height, the loading screen's light, and no blur under him; from step 10
    /// nothing but the blur. With no screen chosen, the blur alone.
    #[test]
    fn harry_running_placed_once() {
        let mut w = world();
        w.harry.bones.fit(18);
        w.play.loading_screen = HARRY_RUNNING;
        w.play.process_flags = MAP_CHANGE;
        w.play.arrival = Point { x: 4096, z: -4096, loading_screen: 1, ..Point::default() };
        with_services(Path::new("/nonexistent"), |s| {
            draw(&mut w, s);
            assert_eq!((w.fade.status, w.fade.speed), (FADING_IN, FADE_SPEED));
            assert_eq!(w.harry.position, [4096, RUNNING_HEIGHT, -4096]);
            assert_eq!(w.states.play_state, PLACED, "the play state moved on by one");
            assert_eq!(w.environment.attachment, Attachment::for_loading_screen());
            assert_eq!(w.effects.blur, None, "Harry runs sharp");
            w.harry.position = [1, 2, 3];
            draw(&mut w, s);
            assert_eq!(w.harry.position, [1, 2, 3]);
            assert_eq!(w.effects.blur, None, "Harry runs sharp");
            w.fade.status = 0;
            w.states.steps[0] = LAST_STEP;
            draw(&mut w, s);
            assert_eq!(w.fade.status, 0);
            assert!(w.effects.blur.is_some(), "from step 10 the last picture dies away");
            w.effects.blur = None;
            w.play.loading_screen = 0;
            w.states.steps[0] = 3;
            draw(&mut w, s);
            assert!(w.effects.blur.is_some(), "no screen chosen: the blur alone");
        });
    }

    /// The loading screen's first frame (decision LIGHTFRAME) applies presets 0 and 0 at once with the loading
    /// screen's light.
    #[test]
    fn loading_screen_presets() {
        let mut d = GameData { sine: crate::chars::testing::sine(), ..GameData::default() };
        d.tables3d.light.presets = (0..3).map(|i| Preset { darkness: i + 10, ..Preset::default() }).collect();
        let mut w = World::new(Arc::new(d));
        w.harry.bones.fit(18);
        w.play.loading_screen = HARRY_RUNNING;
        w.environment.attachment = Attachment::on_chest();
        with_services(Path::new("/nonexistent"), |s| draw(&mut w, s));
        let env = &w.environment;
        assert_eq!((env.chosen[0].preset.darkness, env.chosen[1].preset.darkness), (10, 10));
        assert_eq!((env.transition, env.no_flashlight), (None, true));
        assert_eq!(env.attachment, Attachment::for_loading_screen());
    }

    /// Harry's run cycle (decision ENTERCALLS): its status his on the first frame; at an eighth of a second a frame,
    /// one keyframe a frame from keyframe 26, keyframe 44 on the 18th frame and back to 26 on the 19th, in a loop.
    #[test]
    fn harry_runs_keyframes_26_to_44() {
        let mut w = world();
        w.harry.bones.fit(18);
        let mut m = chars::KindModel::default();
        m.kind = chars::HARRY;
        m.anim_file = Some(Arc::new(crate::chars::testing::anim()));
        w.chars.models.kinds.push(m);
        w.play.loading_screen = HARRY_RUNNING;
        w.harry.anim.status = 5;
        w.clock.delta_time = 512;
        with_services(Path::new("/nonexistent"), |s| {
            draw(&mut w, s);
            assert_eq!(w.map.entering.run_cycle, AnimInfo { status: 5, ..RUN_CYCLE });
            assert_eq!(w.harry.anim.keyframe, 27);
            for _ in 1..18 {
                draw(&mut w, s);
            }
            assert_eq!(w.harry.anim.keyframe, 44);
            draw(&mut w, s);
            assert_eq!((w.harry.anim.keyframe, w.harry.anim.status), (26, 5));
        });
    }
}
