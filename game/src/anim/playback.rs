// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Playing an animation (translation anim/playback.rs, anim/anm.rs): the bones set from two keyframes and a blend, and
//! the three ways an anim status plays (once, in a loop, a linear blend), each moving the model's time on by its speed
//! for the frame's time step.

use super::bones::{Bone, Bones, IDENTITY};
use super::{AnimInfo, Duration, ModelAnim, Playback};
use crate::records::anims::{Anim, HarryKeyframes, Keyframe};

/// Harry's torso and hips: the torso takes the hips' translation (playback.rs:16-18).
const HARRY_TORSO: usize = 1;
const HARRY_HIPS: usize = 11;

/// The start of keyframe `keyframe` on the timeline.
fn keyframe_time(keyframe: i32) -> i32 {
    keyframe.wrapping_shl(12)
}

/// The keyframe at time `time`.
fn keyframe_at(time: i32) -> i32 {
    time >> 12
}

/// The blend from that keyframe to the next at time `time`.
fn blend_at(time: i32) -> i32 {
    time & 0xFFF
}

/// What a model's pose is read from: its animation file, the keyframe sets that follow it (Harry's weapon's and his
/// map's, numbered on from his base file's: anm.rs:5-7), and, for Harry, the bones he holds still (his upper and lower
/// body play apart: only the others are animated, and his torso takes his hips' translation).
#[derive(Clone, Copy, Debug)]
pub struct Pose<'a> {
    pub file: &'a Anim,
    pub more: &'a [&'a HarryKeyframes],
    pub harry_still_bones: Option<u32>,
    /// Only these bones are animated (a character's two bodies on one bone set; none: the file's own).
    pub only_bones: Option<u32>,
}

impl<'a> Pose<'a> {
    /// A model's pose from its animation file alone.
    pub fn of(file: &'a Anim) -> Pose<'a> {
        Pose { file, more: &[], harry_still_bones: None, only_bones: None }
    }

    /// A model's pose from its animation file on only the bones `bones`.
    pub fn only(file: &'a Anim, bones: u32) -> Pose<'a> {
        Pose { file, more: &[], harry_still_bones: None, only_bones: Some(bones) }
    }

    /// Keyframe `n`: the file's, or the set that numbers it.
    pub fn keyframe(&self, n: i32) -> Option<&'a Keyframe> {
        let n = usize::try_from(n).ok()?;
        if let Some(k) = self.file.keyframes.get(n) {
            return Some(k);
        }
        self.more.iter().find_map(|set| n.checked_sub(set.first as usize).and_then(|i| set.keyframes.get(i)))
    }
}

/// Sets the bones up for the animation file `file`: bone 0 a root with no turn or move, every other bone a child of
/// its parent in the bind pose; a bone the animation doesn't move keeps the bind pose's translation (scaled up), one it
/// doesn't turn no turn (playback.rs:45-67). Its other values are left as they were.
pub fn init_bones(file: &Anim, bones: &mut Bones) {
    bones.fit((file.bone_count as usize).max(1));
    bones.list[0] = Bone { parent: None, local: IDENTITY, fresh: 0, ..bones.list[0] };
    for bone in 1..file.bone_count as usize {
        let pose = file.bones[bone];
        let b = &mut bones.list[bone];
        b.parent = usize::try_from(pose.parent).ok();
        if pose.translation < 0 {
            for i in 0..3 {
                b.local.translation[i] = (pose.initial_translation[i] as i32).wrapping_shl(file.scale_log2 as u32);
            }
        }
        if pose.rotation < 0 {
            b.local.rotation = IDENTITY.rotation;
        }
    }
}

/// Sets the animated bones between keyframes `keyframe0` and `keyframe1` blended by `alpha` (in 1/4096): translations
/// (scaled up by the file's scale) and rotations, each bone marked out of date (playback.rs:76-133). With no
/// `keyframe1` (past the last, read at a blend of 0) the bones are `keyframe0`'s.
pub fn set_pose(pose: &Pose, bones: &mut Bones, keyframe0: i32, keyframe1: i32, alpha: i32) {
    let file = pose.file;
    // A keyframe no held set has: the map's set changed under an animation still at its end (the lift's last frames as the
    // next place's keyframes are read); the original draws from whatever lies there, under the fade. The bones stay as they
    // were.
    let Some(from) = pose.keyframe(keyframe0) else { return };
    let to = pose.keyframe(keyframe1).unwrap_or(from);
    let animated = match (pose.harry_still_bones, pose.only_bones) {
        (Some(still), _) => !still,
        (None, Some(bones)) => bones,
        (None, None) => file.active_bones,
    };
    let scale = file.scale_log2 as u32;
    let rotations_at = from.translations.len();
    bones.fit(file.bone_count as usize);

    for bone in 1..file.bone_count as usize {
        // Bit `bone` of the mask, the shift taken on its low 5 bits.
        if animated & 1u32.wrapping_shl(bone as u32) == 0 {
            continue;
        }
        let bind = file.bones[bone];
        let b = &mut bones.list[bone];
        b.fresh = 0;
        let translation = bind.translation as i32;
        if translation >= 0 {
            let at = (translation * 3) as usize;
            for i in 0..3 {
                let a = from.value(at + i) as i32;
                let c = to.value(at + i) as i32;
                let blend = (c - a).wrapping_mul(alpha).wrapping_shr(12u32.wrapping_sub(scale));
                b.local.translation[i] = a.wrapping_shl(scale).wrapping_add(blend);
            }
            if translation == 0 {
                b.local.translation[1] = b.local.translation[1].wrapping_sub(file.root_y_offset as i32);
            }
        }
        let rotation = bind.rotation as i32;
        if rotation >= 0 {
            let at = rotations_at + (rotation * 9) as usize;
            for row in 0..3 {
                for col in 0..3 {
                    let k = at + 3 * row + col;
                    let (a, c) = (from.value(k) as i32, to.value(k) as i32);
                    b.local.rotation[row][col] = ((a << 5).wrapping_add((c - a).wrapping_mul(alpha) >> 7)) as i16 as i32;
                }
            }
        }
    }

    if pose.harry_still_bones.is_some() {
        bones.list[HARRY_TORSO].local.translation = bones.list[HARRY_HIPS].local.translation;
    }
}

/// How fast `info` plays: its constant, or what the model's speed function gives (playback.rs:179-187).
pub fn duration(info: &AnimInfo, speed: &mut dyn FnMut() -> i32) -> i32 {
    match info.duration {
        Duration::Constant(d) => d,
        Duration::Variable => speed(),
    }
}

/// How far the animation moves on this frame: its speed for the frame's time step, 0 while it is locked (the speed then
/// not asked; playback.rs:192-198).
fn timestep(anim: &ModelAnim, info: &AnimInfo, delta_time: i32, speed: &mut dyn FnMut() -> i32) -> i32 {
    if !anim.unlocked {
        return 0;
    }
    let d = duration(info, speed);
    ((d as i64 * delta_time as i64) >> 12) as i32
}

/// Plays the model's animation for the frame by its anim info `info` on `bones` (playback.rs:154-173): `delta_time` the
/// frame's time step, `speed` the model's speed function for a variable duration.
pub fn play(anim: &mut ModelAnim, info: &AnimInfo, pose: &Pose, bones: &mut Bones, delta_time: i32, speed: &mut dyn FnMut() -> i32) {
    match info.playback {
        Playback::Once => play_once(anim, info, pose, bones, delta_time, speed),
        Playback::Loop => play_loop(anim, info, pose, bones, delta_time, speed),
        Playback::BlendLinear => blend_linear(anim, info, pose, bones, delta_time, speed),
    }
}

/// Once: the time moves on (forwards or backwards) and stops at the first or last keyframe, where the model links to
/// the next status; the bones are set between the keyframe and the next (playback.rs:204-233).
fn play_once(anim: &mut ModelAnim, info: &AnimInfo, pose: &Pose, bones: &mut Bones, delta_time: i32, speed: &mut dyn FnMut() -> i32) {
    let step = timestep(anim, info, delta_time, speed);
    let mut time = anim.time;
    let mut ended = false;
    if step != 0 {
        time = time.wrapping_add(step);
        let end = keyframe_time(info.end_keyframe as i32);
        if time >= end {
            time = end;
            ended = true;
        } else {
            let start = keyframe_time(info.start_keyframe as i32);
            if time <= start {
                time = start;
                ended = true;
            }
        }
    }
    let keyframe = keyframe_at(time);
    if anim.sets_bones() {
        set_pose(pose, bones, keyframe, keyframe + 1, blend_at(time));
    }
    anim.time = time;
    anim.keyframe = keyframe as i16;
    anim.alpha = 0;
    if ended {
        anim.status = info.link_status;
    }
}

/// In a loop: the time moves on and wraps round the keyframes from the first to the last, the last blending into the
/// first; the bones are set between the keyframe and the next (playback.rs:239-263). As in the game, a range with no
/// keyframes never ends.
fn play_loop(anim: &mut ModelAnim, info: &AnimInfo, pose: &Pose, bones: &mut Bones, delta_time: i32, speed: &mut dyn FnMut() -> i32) {
    let last = info.end_keyframe as i32;
    let first = info.start_keyframe as i32;
    let after = last + 1;
    let (start, end, length) = (keyframe_time(first), keyframe_time(after), keyframe_time(after - first));
    let step = timestep(anim, info, delta_time, speed);
    let mut time = anim.time.wrapping_add(step);
    while time < start {
        time = time.wrapping_add(length);
    }
    while time >= end {
        time = time.wrapping_sub(length);
    }
    let keyframe = keyframe_at(time);
    let next = if keyframe + 1 == after { first } else { keyframe + 1 };
    if anim.sets_bones() {
        set_pose(pose, bones, keyframe, next, blend_at(time));
    }
    anim.time = time;
    anim.keyframe = keyframe as i16;
    anim.alpha = 0;
}

/// A linear blend from the start keyframe (the model's keyframe when it is -1) to the end keyframe: the blend moves on,
/// the time is whichever keyframe is nearer, and at the end the model holds the end keyframe and links to the next
/// status (playback.rs:269-292).
fn blend_linear(anim: &mut ModelAnim, info: &AnimInfo, pose: &Pose, bones: &mut Bones, delta_time: i32, speed: &mut dyn FnMut() -> i32) {
    let mut from = info.start_keyframe as i32;
    let to = info.end_keyframe as i32;
    if from == -1 {
        from = anim.keyframe as i32;
    }
    let step = timestep(anim, info, delta_time, speed);
    let mut alpha = (anim.alpha as i32).wrapping_add(step);
    anim.time = keyframe_time(if alpha >= 2048 { to } else { from });
    let mut ended = false;
    if alpha >= 4096 {
        from = to;
        anim.keyframe = to as i16;
        alpha = 0;
        ended = true;
    }
    if anim.sets_bones() {
        set_pose(pose, bones, from, to, alpha);
    }
    anim.alpha = alpha as i16;
    if ended {
        anim.status = info.link_status;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::anims::Bone as BindPose;

    /// Two bones: the root, and bone 1 with translation 0 and rotation 0 in each keyframe (scale 2, root y offset 3);
    /// three keyframes.
    fn anim() -> Anim {
        let key = |t: [i8; 3], r: [i8; 9]| Keyframe {
            translations: t.iter().map(|&v| v as u8).collect(),
            rotations: r.iter().map(|&v| v as u8).collect(),
        };
        Anim {
            bone_count: 2,
            translated_bones: 1,
            rotated_bones: 1,
            active_bones: 0b10,
            scale_log2: 2,
            root_y_offset: 3,
            bones: vec![
                BindPose { parent: -1, rotation: -1, translation: -1, initial_translation: [0; 3] },
                BindPose { parent: 0, rotation: 0, translation: 0, initial_translation: [0; 3] },
            ],
            keyframes: vec![
                key([10, -20, 30], [127, 0, 0, 0, 127, 0, 0, 0, 127]),
                key([20, -10, 0], [64, -128, 0, 0, 64, 0, 0, 0, 127]),
                key([0, 0, 0], [0, 0, 0, 0, 0, 0, 0, 0, 0]),
            ],
        }
    }

    fn info(playback: Playback, start: i16, end: i16, speed: i32) -> AnimInfo {
        AnimInfo { playback, status: 4, link_status: 9, duration: Duration::Constant(speed), start_keyframe: start, end_keyframe: end }
    }

    /// 30 keyframes a second for one frame at 30 frames a second's time step (136 / 4096 s): 4080 a frame.
    const SPEED: i32 = 30 << 12;
    const DELTA: i32 = 136;

    fn no_speed() -> impl FnMut() -> i32 {
        || panic!("a constant duration asks no speed function")
    }

    /// Keyframes 0 and 1 blended by half, by playback.rs:105-123's sums: translation a << 2 + ((b - a) x 2048 >> 10),
    /// the root's y less 3; rotation (a << 5) + ((b - a) x 2048 >> 7).
    #[test]
    fn keyframe_and_blend() {
        let a = anim();
        let mut bones = Bones::default();
        init_bones(&a, &mut bones);
        bones.list[1].fresh = 5;
        set_pose(&Pose::of(&a), &mut bones, 0, 1, 2048);
        let b = bones.list[1];
        assert_eq!(b.local.translation, [60, -63, 60]);
        assert_eq!(b.local.rotation, [[3056, -2048, 0], [0, 3056, 0], [0, 0, 4064]]);
        assert_eq!(b.fresh, 0, "set out of date");
        assert_eq!(b.parent, Some(0));
        // A blend of 0 is keyframe 0 itself, with or without a next keyframe.
        set_pose(&Pose::of(&a), &mut bones, 0, 7, 0);
        assert_eq!(bones.list[1].local.translation, [40, -83, 120]);
        // A bone outside the active bones is left as it was.
        let mut still = Anim { active_bones: 0, ..a.clone() };
        still.bones[1].translation = 0;
        set_pose(&Pose::of(&still), &mut bones, 1, 1, 0);
        assert_eq!(bones.list[1].local.translation, [40, -83, 120]);
    }

    /// Harry: his still bones are the animated bones' complement, and his torso takes his hips' translation.
    #[test]
    fn harry_holds_his_still_bones_and_torso_takes_hips() {
        let mut a = anim();
        a.bone_count = 12;
        a.bones.resize(12, BindPose { parent: 0, rotation: -1, translation: -1, initial_translation: [1, 2, 3] });
        let mut bones = Bones::default();
        init_bones(&a, &mut bones);
        assert_eq!(bones.list[11].local.translation, [4, 8, 12], "bind pose translation scaled up by 2");
        assert_eq!(bones.list[11].local.rotation, IDENTITY.rotation);
        bones.list[11].local.translation = [7, 8, 9];
        let pose = Pose { file: &a, more: &[], harry_still_bones: Some(!0b10), only_bones: None };
        set_pose(&pose, &mut bones, 1, 1, 0);
        assert_eq!(bones.list[1].local.translation, [7, 8, 9]);
        let pose = Pose { file: &a, more: &[], harry_still_bones: Some(!0), only_bones: None };
        bones.list[1].fresh = 3;
        set_pose(&pose, &mut bones, 0, 0, 0);
        assert_eq!(bones.list[1].fresh, 3, "every bone held still");
    }

    /// A keyframe past the file's comes from the set that numbers it.
    #[test]
    fn keyframes_past_the_file() {
        let a = anim();
        let weapon = HarryKeyframes { first: 3, keyframes: vec![a.keyframes[1].clone()] };
        let map = HarryKeyframes { first: 10, keyframes: vec![a.keyframes[0].clone(), a.keyframes[2].clone()] };
        let sets = [&weapon, &map];
        let pose = Pose { file: &a, more: &sets, harry_still_bones: None, only_bones: None };
        assert_eq!(pose.keyframe(3), Some(&a.keyframes[1]));
        assert_eq!(pose.keyframe(11), Some(&a.keyframes[2]));
        assert_eq!(pose.keyframe(5), None);
        assert_eq!(pose.keyframe(-1), None);
    }

    /// Once, keyframes 0 to 2 at 4080 a frame: frame 1 at 4080 (keyframe 0), frame 2 at 8160 (keyframe 1), frame 3
    /// held at 8192 (keyframe 2, blend 0) and linked to status 9. Locked, it does not move.
    #[test]
    fn play_once_counts_frames_to_its_end() {
        let a = anim();
        let mut bones = Bones::default();
        init_bones(&a, &mut bones);
        let i = info(Playback::Once, 0, 2, SPEED);
        let mut m = ModelAnim { status: 4, unlocked: true, visible: true, ..ModelAnim::default() };
        let mut frames = Vec::new();
        for _ in 0..3 {
            play(&mut m, &i, &Pose::of(&a), &mut bones, DELTA, &mut no_speed());
            frames.push((m.time, m.keyframe, m.status));
        }
        assert_eq!(frames, [(4080, 0, 4), (8160, 1, 4), (8192, 2, 9)]);
        assert_eq!(bones.list[1].local.translation, [0, -3, 0], "keyframe 2 with no keyframe 3 at blend 0");
        let mut locked = ModelAnim { status: 4, time: 100, visible: true, ..ModelAnim::default() };
        play(&mut locked, &i, &Pose::of(&a), &mut bones, DELTA, &mut no_speed());
        assert_eq!((locked.time, locked.keyframe, locked.status), (100, 0, 4));
        // Backwards past the start: held at keyframe 1's start and linked.
        let back = info(Playback::Once, 1, 2, -SPEED);
        let mut m = ModelAnim { status: 4, time: 5000, unlocked: true, ..ModelAnim::default() };
        play(&mut m, &back, &Pose::of(&a), &mut bones, DELTA, &mut no_speed());
        assert_eq!((m.time, m.keyframe, m.status), (4096, 1, 9));
    }

    /// In a loop over keyframes 0 and 1 (8192 long): 8000 + 4080 wraps to 3888; at 4500 keyframe 1 blends into the
    /// first, keyframe 0. A variable speed is asked once a frame.
    #[test]
    fn play_loop_wraps() {
        let a = anim();
        let mut bones = Bones::default();
        init_bones(&a, &mut bones);
        let i = info(Playback::Loop, 0, 1, SPEED);
        let mut m = ModelAnim { status: 4, time: 8000, unlocked: true, ..ModelAnim::default() };
        play(&mut m, &i, &Pose::of(&a), &mut bones, DELTA, &mut no_speed());
        assert_eq!((m.time, m.keyframe, m.status), (3888, 0, 4));
        let variable = AnimInfo { duration: Duration::Variable, ..i };
        let mut asked = 0;
        let mut m = ModelAnim { status: 4, time: 404, unlocked: true, visible: true, ..ModelAnim::default() };
        play(&mut m, &variable, &Pose::of(&a), &mut bones, DELTA, &mut || {
            asked += 1;
            SPEED
        });
        assert_eq!((asked, m.time, m.keyframe), (1, 4484, 1));
        // Keyframe 1 to keyframe 0 by 388: x = 20 << 2 + ((10 - 20) x 388 >> 10) = 80 - 4.
        assert_eq!(bones.list[1].local.translation[0], 76);
    }

    /// A linear blend from the model's keyframe (start -1) to keyframe 2, 4080 a frame: frame 1 at blend 4080, the time
    /// keyframe 2's; frame 2 held on keyframe 2, blend 0, linked.
    #[test]
    fn blend_linear_holds_at_its_end() {
        let a = anim();
        let mut bones = Bones::default();
        init_bones(&a, &mut bones);
        let i = info(Playback::BlendLinear, -1, 2, SPEED);
        let mut m = ModelAnim { status: 4, keyframe: 1, unlocked: true, visible: true, ..ModelAnim::default() };
        play(&mut m, &i, &Pose::of(&a), &mut bones, DELTA, &mut no_speed());
        assert_eq!((m.time, m.keyframe, m.alpha, m.status), (8192, 1, 4080, 4));
        // Keyframe 1 to 2 by 4080: x = 80 + ((0 - 20) x 4080 >> 10) = 80 - 80.
        assert_eq!(bones.list[1].local.translation[0], 0);
        play(&mut m, &i, &Pose::of(&a), &mut bones, DELTA, &mut no_speed());
        assert_eq!((m.time, m.keyframe, m.alpha, m.status), (8192, 2, 0, 9));
        let slow = info(Playback::BlendLinear, 0, 2, 1000 << 12);
        let mut m = ModelAnim { status: 4, unlocked: true, ..ModelAnim::default() };
        play(&mut m, &slow, &Pose::of(&a), &mut bones, 1, &mut no_speed());
        assert_eq!((m.time, m.alpha), (0, 1000), "nearer the start keyframe below half");
    }
}
