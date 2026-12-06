// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! A cutscene's tracks at a time on its timeline (translation anim/dms.rs): where a character is and how it is turned,
//! and where the camera is and looks, each blended between the track's two keyframes there.
//!
//! The time is in 1/4096 playback frames (30 a second); a track's keyframes are kept only where something moves, its
//! holds mapping a run of playback frames to one keyframe; the timeline is cut into segments (the shots), the last
//! frame of one not blended into the next one's first. Positions are 1/256 from the cutscene's origin, returned as the
//! world's 1/4096; angles 4096 a turn.
//!
//! The camera's field of view each step is its projection distance (`CameraAt::projection`), which the places set on
//! the camera and the hand-over gives the engine; a new shot is a new segment (`shot_at`, `new_shot`), where the
//! drawing cuts instead of blending the last two steps' cameras. Also the track's two helpers the game's code holds but
//! never calls: the projection for a field of view (`projection_for`) and the 22.5-degree test of two rotations
//! (`rotations_differ`).

use crate::GameData;
use crate::maths::{self, Vector};
use crate::records::anims::{CameraKey, CharacterKey, Cutscene, Hold, Segment};

/// Where a playback frame is in its segment (dms.rs:21-25).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentFrame {
    /// Blended with the next frame.
    Blending,
    /// The only frame of a one-frame segment.
    Single,
    /// The last frame of a longer segment, blended from the frame before.
    Last,
}

/// `from` + (`to` - `from`) x `alpha` (in 1/4096, the full product), as a keyframe component (dms.rs:147-150).
fn lerp_component(from: i16, to: i16, alpha: i32) -> i16 {
    let step = ((to as i32 - from as i32) as i64 * alpha as i64) >> 12;
    (from as i32).wrapping_add(step as i32) as i16
}

/// The low 12 bits of `angle` as a signed angle (dms.rs:153-155).
fn signed_12(angle: i32) -> i32 {
    angle << 20 >> 20
}

/// A position from the origin `origin` (1/256) as a world position (1/4096: dms.rs:158-164).
fn place(at: [i16; 3], origin: [i32; 3]) -> Vector {
    std::array::from_fn(|i| (at[i] as i32).wrapping_add(origin[i]) << 4)
}

/// `from` turned toward `to` the shorter way round by `alpha`, as a signed angle (dms.rs:373-376).
pub fn lerp_angle(from: i16, to: i16, alpha: i32) -> i32 {
    let step = ((signed_12(to as i32 - from as i32) as i64 * alpha as i64) >> 12) as i32;
    signed_12(step.wrapping_add(from as i32))
}

/// Where playback frame `time` is in its segment (dms.rs:339-348).
pub fn segment_frame(time: i32, segments: &[Segment]) -> SegmentFrame {
    let frame = time >> 12;
    for segment in segments {
        let (start, length) = (segment.start as i32, segment.frames as i32);
        if frame == start + length - 1 {
            return if length > 1 { SegmentFrame::Last } else { SegmentFrame::Single };
        }
    }
    SegmentFrame::Blending
}

/// The keyframe (of `count`) for playback frame `frame`: a held frame's keyframe, else the frame less the frames the
/// holds before it skip, within the track's keyframes (dms.rs:355-368).
pub fn keyframe_for_frame(frame: i32, count: usize, holds: &[Hold]) -> usize {
    let mut keyframe = frame;
    for hold in holds {
        if frame < hold.start as i32 {
            break;
        }
        if frame <= hold.end as i32 {
            keyframe = hold.keyframe as i32;
            break;
        }
        keyframe = keyframe.wrapping_sub(hold.end as i32 - hold.start as i32);
    }
    keyframe.min(count as i32 - 1).max(0) as usize
}

/// The two keyframes (of `count`) to blend at `time` and the blend: a segment's last frame blended from the frame
/// before it (a blend of 1.0 and more), a one-frame segment held (dms.rs:324-333).
pub fn keyframes_at(time: i32, count: usize, holds: &[Hold], segments: &[Segment]) -> (usize, usize, i32) {
    let frame = time >> 12;
    let (from, to, alpha) = match segment_frame(time, segments) {
        SegmentFrame::Blending => (frame, frame.wrapping_add(1), time & 0xFFF),
        SegmentFrame::Single => (frame, frame, 0),
        SegmentFrame::Last => (frame.wrapping_sub(1), frame, (time & 0xFFF) + 0x1000),
    };
    (keyframe_for_frame(from, count, holds), keyframe_for_frame(to, count, holds), alpha)
}

/// `previous` blended into `next` by `alpha`: the position straight, each angle the shorter way round (dms.rs:259-273).
pub fn blend_character(previous: CharacterKey, next: CharacterKey, alpha: i32) -> CharacterKey {
    CharacterKey {
        position: std::array::from_fn(|i| lerp_component(previous.position[i], next.position[i], alpha)),
        rotation: std::array::from_fn(|i| lerp_angle(previous.rotation[i], next.rotation[i], alpha) as i16),
    }
}

/// `previous` blended into `next` by `alpha`: the positions and the projection straight, the unused angle the shorter
/// way round (dms.rs:306-318).
pub fn blend_camera(previous: CameraKey, next: CameraKey, alpha: i32) -> CameraKey {
    let lerp = |from: [i16; 3], to: [i16; 3]| std::array::from_fn(|i| lerp_component(from[i], to[i], alpha));
    CameraKey {
        position: lerp(previous.position, next.position),
        look_at: lerp(previous.look_at, next.look_at),
        unused_angle: lerp_angle(previous.unused_angle, next.unused_angle, alpha) as i16,
        projection: lerp_component(previous.projection, next.projection, alpha),
    }
}

/// Where character track `index` is at `time`: its position (the world's 1/4096) and its rotation (dms.rs:245-254).
pub fn character_at(cutscene: &Cutscene, index: usize, time: i32) -> (Vector, [i16; 3]) {
    let track = &cutscene.characters[index];
    let (previous, next, alpha) = keyframes_at(time, track.keyframes.len(), &track.holds, &cutscene.segments);
    let blended = blend_character(track.keyframes[previous], track.keyframes[next], alpha);
    (place(blended.position, cutscene.origin), blended.rotation)
}

/// Where the character named `name` (its first four letters) is at `time`. None when the cutscene has no track of
/// that name: the game then takes zeros and puts its debug text at (50, 90) (dms.rs:195-204).
pub fn character(cutscene: &Cutscene, name: &[u8], time: i32) -> Option<(Vector, [i16; 3])> {
    cutscene.character(name).map(|index| character_at(cutscene, index, time))
}

/// The camera at a time: where it is and what it looks at (the world's 1/4096), the angle nothing uses, and the
/// projection distance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CameraAt {
    pub position: Vector,
    pub look_at: Vector,
    pub unused_angle: i16,
    pub projection: i32,
}

/// The camera at `time` (dms.rs:279-300).
pub fn camera_at(cutscene: &Cutscene, time: i32) -> CameraAt {
    let track = &cutscene.camera;
    let (previous, next, alpha) = keyframes_at(time, track.keyframes.len(), &track.holds, &cutscene.segments);
    let blended = blend_camera(track.keyframes[previous], track.keyframes[next], alpha);
    CameraAt {
        position: place(blended.position, cutscene.origin),
        look_at: place(blended.look_at, cutscene.origin),
        unused_angle: blended.unused_angle,
        projection: blended.projection as i32,
    }
}

/// The shot (the segment) playback frame `time` is in: the first segment whose frames hold it; none past the
/// segments (dms.rs:386: a segment by its number).
pub fn shot_at(time: i32, segments: &[Segment]) -> Option<usize> {
    let frame = time >> 12;
    segments.iter().position(|s| (s.start as i32..s.start as i32 + s.frames as i32).contains(&frame))
}

/// Whether the track's camera at `time` is in another shot than at `before`: the drawing cuts there.
pub fn new_shot(before: i32, time: i32, segments: &[Segment]) -> bool {
    shot_at(before, segments) != shot_at(time, segments)
}

/// The projection distance giving a field of view of `angle` (4096 a turn) across a picture 192 wide: 96 over the
/// tangent of its half, from the game's sine and cosine (dms.rs:396; the game's code never calls it). A field of view
/// of 0 has none.
pub fn projection_for(data: &GameData, angle: i16) -> Option<i16> {
    let half = angle as i32 / 2;
    let (cos, sin) = (maths::cos(data, half), maths::sin(data, half));
    cos.wrapping_mul(96).checked_div(sin).map(|p| p as i16)
}

/// Whether two rotations differ by more than 22.5 degrees (256) on an axis (dms.rs:408; the game's code never calls
/// it).
pub fn rotations_differ(a: [i16; 3], b: [i16; 3]) -> bool {
    a.iter().zip(&b).any(|(&x, &y)| (x as i32 - y as i32).abs() > 256)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::anims::{CameraTrack, CharacterTrack};

    /// The shots: frames 0-3 the first, 4 the second, 5-14 the third, none after; a new shot between frames 3 and 4,
    /// none inside the third.
    #[test]
    fn shots() {
        let s = segments();
        assert_eq!(shot_at(3 << 12, &s), Some(0));
        assert_eq!(shot_at((4 << 12) + 4095, &s), Some(1));
        assert_eq!(shot_at(14 << 12, &s), Some(2));
        assert_eq!(shot_at(15 << 12, &s), None);
        assert!(new_shot((3 << 12) + 4000, 4 << 12, &s));
        assert!(!new_shot(6 << 12, 13 << 12, &s));
    }

    /// The projection for a field of view: 90 degrees (1024) is 96 (the tangent of 45 degrees is 1), 60 degrees about
    /// 166; none for 0.
    #[test]
    fn projections_for_fields_of_view() {
        let d = GameData { sine: crate::chars::testing::sine(), ..GameData::default() };
        assert_eq!(projection_for(&d, 1024), Some(96));
        let sixty = projection_for(&d, 683).unwrap();
        assert!((165..=167).contains(&sixty), "{sixty}");
        assert_eq!(projection_for(&d, 0), None);
    }

    /// Two rotations differ past 256 on any axis.
    #[test]
    fn rotations() {
        assert!(!rotations_differ([0, 100, 0], [0, 356, -256]));
        assert!(rotations_differ([0, 100, 0], [0, 357, 0]));
        assert!(rotations_differ([300, 0, 0], [0, 0, 0]));
    }

    fn segments() -> Vec<Segment> {
        vec![Segment { start: 0, frames: 4 }, Segment { start: 4, frames: 1 }, Segment { start: 5, frames: 10 }]
    }

    /// Frame 3 ends the first segment (its last), frame 4 is a one-frame segment, frame 6 blends.
    #[test]
    fn segment_frames() {
        let s = segments();
        assert_eq!(segment_frame(3 << 12, &s), SegmentFrame::Last);
        assert_eq!(segment_frame((4 << 12) + 100, &s), SegmentFrame::Single);
        assert_eq!(segment_frame(6 << 12, &s), SegmentFrame::Blending);
    }

    /// Holds 2..=5 on keyframe 2 and 8..=9 on keyframe 5: frame 4 is keyframe 2, frame 7 is 7 - 3 = 4, frame 12 is 12 - 3
    /// - 1 = 8, held to the last of 7 keyframes.
    #[test]
    fn keyframes_by_holds() {
        let holds = [Hold { start: 2, end: 5, keyframe: 2 }, Hold { start: 8, end: 9, keyframe: 5 }];
        assert_eq!(keyframe_for_frame(1, 7, &holds), 1);
        assert_eq!(keyframe_for_frame(4, 7, &holds), 2);
        assert_eq!(keyframe_for_frame(7, 7, &holds), 4);
        assert_eq!(keyframe_for_frame(9, 7, &holds), 5);
        assert_eq!(keyframe_for_frame(12, 7, &holds), 6);
        assert_eq!(keyframe_for_frame(-3, 7, &holds), 0);
        // The last frame of a segment blends from the frame before: frame 3 at 0x800 is keyframes 2 and 3 by 0x1800.
        assert_eq!(keyframes_at((3 << 12) + 0x800, 20, &[], &segments()), (2, 3, 0x1800));
        assert_eq!(keyframes_at((4 << 12) + 0x800, 20, &[], &segments()), (4, 4, 0));
        assert_eq!(keyframes_at((6 << 12) + 0x400, 20, &[], &segments()), (6, 7, 0x400));
    }

    /// The angle the shorter way round: 4000 to 100 by half is 4000 + 196 / 2 = 4098, 2 as a signed angle.
    #[test]
    fn angles_the_shorter_way() {
        assert_eq!(lerp_angle(4000, 100, 2048), 2);
        assert_eq!(lerp_angle(0, 1000, 1024), 250);
        assert_eq!(lerp_angle(-100, 100, 4096), 100);
    }

    /// A character and the camera at a time, from the origin (1000, -2, 3) in 1/256: frame 0 at 0x400, a quarter of the
    /// way from keyframe 0 to keyframe 1.
    #[test]
    fn tracks_at_a_time() {
        let cutscene = Cutscene {
            origin: [1000, -2, 3],
            segments: vec![Segment { start: 0, frames: 10 }],
            characters: vec![CharacterTrack {
                name: b"HERO".to_vec(),
                holds: vec![],
                keyframes: vec![
                    CharacterKey { position: [0, 8, -40], rotation: [0, 4000, 10] },
                    CharacterKey { position: [100, 8, 40], rotation: [0, 96, 10] },
                ],
            }],
            camera: CameraTrack {
                holds: vec![],
                keyframes: vec![
                    CameraKey { position: [0, 0, 0], look_at: [10, 10, 10], unused_angle: 0, projection: 256 },
                    CameraKey { position: [400, -400, 4], look_at: [10, 10, 10], unused_angle: 0, projection: 512 },
                ],
            },
        };
        let (position, rotation) = character(&cutscene, b"HERO", 0x400).unwrap();
        // x: 0 + 100 x 0x400 >> 12 = 25, (25 + 1000) << 4; z: -40 + 80 / 4 = -20; yaw 4000 + 192 / 4 = 4048, -48.
        assert_eq!(position, [1025 << 4, 6 << 4, -17 << 4]);
        assert_eq!(rotation, [0, -48, 10]);
        assert_eq!(character(&cutscene, b"HEROINE", 0x400).map(|c| c.1), Some([0, -48, 10]), "four letters");
        assert_eq!(character(&cutscene, b"CHER", 0), None);
        let camera = camera_at(&cutscene, 0x400);
        assert_eq!(camera.position, [1100 << 4, -102 << 4, 4 << 4]);
        assert_eq!(camera.look_at, [1010 << 4, 8 << 4, 13 << 4]);
        assert_eq!(camera.projection, 320);
    }
}
