// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The animations and cutscene tracks, converted once from the disc into our own records (decision MOVE), read by
//! name:
//!
//! - `anims/<NAME>` (`Anim`): a character's animation file (`ANIM/<NAME>.ANM` with its own header): its bones' bind
//!   poses and every keyframe the file holds.
//! - `harry_keyframes/<NAME>` (`HarryKeyframes`): one of Harry's keyframe sets (`ANIM/HB_M*`, `HBM*`, `HB_WEP*`: no
//!   header, keyframes alone in his base animation's layout), with the number its first keyframe has among Harry's
//!   keyframes: his weapon's keyframes follow his base animation's 568, the map's follow from 676 (the numbers the anim
//!   infos give them; translation core/game_states.rs:27, actor/combat.rs:811, anim/files.rs:24).
//! - `cutscenes/<NAME>` (`Cutscene`): a cutscene's tracks (`ANIM/<NAME>.DMS`): one track a character, found by the
//!   first four letters of its name, and the camera's; its segments (the shots) and its origin.
//!
//! Values are the game's own: a keyframe's signed bytes are kept as their bit pattern in a byte string (a translation
//! 3 bytes, shifted right by the animation's `scale_log2`; a rotation a 3x3 matrix in 1/128), a cutscene's positions
//! Q7.8 from its origin (Q23.8), its angles Q12. No count is fixed: every list is as long as the file's.

use engine::named::{Field, Named, Record, Visitor};

/// A bone's bind pose: its parent, where its rotation and translation are in each keyframe (-1: it has none), and the
/// translation it keeps when it has none (shifted right by the animation's `scale_log2`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bone {
    pub parent: i8,
    pub rotation: i8,
    pub translation: i8,
    pub initial_translation: [i8; 3],
}

impl Named for Bone {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.parent.visit_field("parent", v);
        self.rotation.visit_field("rotation", v);
        self.translation.visit_field("translation", v);
        self.initial_translation.visit_field("initial_translation", v);
    }
}

/// One keyframe: each translated bone's translation (3 signed bytes), then each rotated bone's rotation (a 3x3 matrix
/// of signed bytes, row by row, 1/128), as their bit patterns.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keyframe {
    pub translations: Vec<u8>,
    pub rotations: Vec<u8>,
}

impl Keyframe {
    /// Translation `i` (x, y, z).
    pub fn translation(&self, i: usize) -> [i8; 3] {
        std::array::from_fn(|k| self.translations[i * 3 + k] as i8)
    }

    /// Rotation `i`'s matrix, row by row.
    pub fn rotation(&self, i: usize) -> [i8; 9] {
        std::array::from_fn(|k| self.rotations[i * 9 + k] as i8)
    }

    /// Value `at` of the keyframe as the game counts its bytes: the translations', then the rotations'.
    pub fn value(&self, at: usize) -> i8 {
        match at.checked_sub(self.translations.len()) {
            None => self.translations[at] as i8,
            Some(r) => self.rotations[r] as i8,
        }
    }
}

impl Named for Keyframe {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.translations.visit_field("translations", v);
        self.rotations.visit_field("rotations", v);
    }
}

/// A character's animation file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Anim {
    /// The bones the animation's character has.
    pub bone_count: u8,
    /// The translations, then the rotations, in each keyframe.
    pub translated_bones: u8,
    pub rotated_bones: u8,
    /// Bit n set: bone n is animated (Harry's come from the game instead).
    pub active_bones: u32,
    /// The translations are stored shifted right by this.
    pub scale_log2: u8,
    /// Taken off the y of the bone whose translation comes first.
    pub root_y_offset: u8,
    /// Each bone's bind pose (`bone_count` of them).
    pub bones: Vec<Bone>,
    /// Every whole keyframe the file holds, from keyframe 0.
    pub keyframes: Vec<Keyframe>,
}

impl Named for Anim {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.bone_count.visit_field("bone_count", v);
        self.translated_bones.visit_field("translated_bones", v);
        self.rotated_bones.visit_field("rotated_bones", v);
        self.active_bones.visit_field("active_bones", v);
        self.scale_log2.visit_field("scale_log2", v);
        self.root_y_offset.visit_field("root_y_offset", v);
        self.bones.visit_field("bones", v);
        self.keyframes.visit_field("keyframes", v);
    }
}

impl Record for Anim {
    const KIND: &'static str = "anims";
}

/// One of Harry's keyframe sets: keyframes in his base animation's layout (1 translation, 17 rotations).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HarryKeyframes {
    /// The number its first keyframe has among Harry's keyframes (the anim infos' numbers).
    pub first: u16,
    /// Every whole keyframe the file holds.
    pub keyframes: Vec<Keyframe>,
}

impl Named for HarryKeyframes {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.first.visit_field("first", v);
        self.keyframes.visit_field("keyframes", v);
    }
}

impl Record for HarryKeyframes {
    const KIND: &'static str = "harry_keyframes";
}

/// A shot of the cutscene's timeline: its first playback frame and its frames (the last frame of one is not blended
/// into the next one's first).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Segment {
    pub start: i16,
    pub frames: i16,
}

impl Named for Segment {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.start.visit_field("start", v);
        self.frames.visit_field("frames", v);
    }
}

/// Playback frames `start..=end` held on keyframe `keyframe`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hold {
    pub start: i16,
    pub end: i16,
    pub keyframe: i16,
}

impl Named for Hold {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.start.visit_field("start", v);
        self.end.visit_field("end", v);
        self.keyframe.visit_field("keyframe", v);
    }
}

/// A character's keyframe: its position (Q7.8 from the origin) and rotation (Q12 angles).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CharacterKey {
    pub position: [i16; 3],
    pub rotation: [i16; 3],
}

impl Named for CharacterKey {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.position.visit_field("position", v);
        self.rotation.visit_field("rotation", v);
    }
}

/// A camera keyframe: where it is and where it looks (Q7.8 from the origin), an angle nothing uses (blended all the
/// same), the projection distance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CameraKey {
    pub position: [i16; 3],
    pub look_at: [i16; 3],
    pub unused_angle: i16,
    pub projection: i16,
}

impl Named for CameraKey {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.position.visit_field("position", v);
        self.look_at.visit_field("look_at", v);
        self.unused_angle.visit_field("unused_angle", v);
        self.projection.visit_field("projection", v);
    }
}

/// A character's track: the first four letters of its name (as the file has them), its holds and keyframes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CharacterTrack {
    pub name: Vec<u8>,
    pub holds: Vec<Hold>,
    pub keyframes: Vec<CharacterKey>,
}

impl Named for CharacterTrack {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.name.visit_field("name", v);
        self.holds.visit_field("holds", v);
        self.keyframes.visit_field("keyframes", v);
    }
}

/// The camera's track: its holds and keyframes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CameraTrack {
    pub holds: Vec<Hold>,
    pub keyframes: Vec<CameraKey>,
}

impl Named for CameraTrack {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.holds.visit_field("holds", v);
        self.keyframes.visit_field("keyframes", v);
    }
}

/// A cutscene's tracks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cutscene {
    /// Added to every keyframe's position (Q23.8).
    pub origin: [i32; 3],
    pub segments: Vec<Segment>,
    pub characters: Vec<CharacterTrack>,
    pub camera: CameraTrack,
}

impl Cutscene {
    /// The first character track whose name starts with the four letters of `name` (a name ending early at a zero, on
    /// either side, matches there), as the game finds a character's track.
    pub fn character(&self, name: &[u8]) -> Option<usize> {
        self.characters.iter().position(|t| {
            for i in 0..4 {
                let (c, n) = (name.get(i).copied().unwrap_or(0), t.name.get(i).copied().unwrap_or(0));
                if c != n {
                    return false;
                }
                if c == 0 {
                    return true;
                }
            }
            true
        })
    }
}

impl Named for Cutscene {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.origin.visit_field("origin", v);
        self.segments.visit_field("segments", v);
        self.characters.visit_field("characters", v);
        self.camera.visit_field("camera", v);
    }
}

impl Record for Cutscene {
    const KIND: &'static str = "cutscenes";
}
