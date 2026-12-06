// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! What the enemies' and the story characters' code shares: an anim status, an animation set, a rate over the frame, a
//! speed eased toward a target, a random roll, a collision shape set from a keyframe, a box seen on the screen, a
//! control state set, a sound played on an animation's keyframe. Each kind's own code is its own module (`stalker`,
//! `cheryl`, the later kinds); its own values are its variant of `KindState`.
//!
//! Facts: the translation's actor/enemy/mod.rs:53-98 (the enemies' helpers), actor/common.rs:1081-1138 (a character's
//! sound on a keyframe, its control state set), gfx/view.rs:455-487 (a box on screen).
//!
//! Fixed numbers here, who decided them (the game's own, all): the sound-played flag (bit 13 of a story character's
//! flags); the loudness 128 and the quieter 64, and the running maps' sounds played quieter or louder (the game's
//! per-map switch); the box's depth window (1..=16382) and its 2-pixel margin round the screen.

use engine::Services;

use super::Character;
use crate::World;
use crate::anim::{self, Pose};
use crate::environment::View;
use crate::maths::{self, Transform};
use crate::records::maps::ShapeKeyframe;
use crate::sound::requests;

/// `x` in 4096ths, as the game's source wrote its numbers (truncated).
pub const fn q12(x: f32) -> i32 {
    (x * 4096.0) as i32
}

/// `x` degrees in 4096ths of a turn (truncated).
pub const fn deg(x: f32) -> i32 {
    (x / 360.0 * 4096.0) as i32
}

/// The length of (`x`, `z`), through 64ths so the squares stay in 32 bits.
pub fn length_xz(x: i32, z: i32) -> i32 {
    let square = |v: i32| (v >> 6).wrapping_mul(v >> 6);
    (maths::sqrt(square(x).wrapping_add(square(z)) as u32) as i32) << 6
}

/// The one word of flags the place's enemies share, whatever their kind (the game's own word, so one kind's holding or
/// biting Harry holds the others back, kept in the grey children's `Pack`): a kind names its own bits in it.
pub fn group_flags(w: &mut World) -> &mut u16 {
    &mut w.chars.stalkers.group_flags
}

/// An anim status: blending into animation `index` (not `active`), then playing it.
pub const fn anim(index: i32, active: bool) -> i32 {
    index * 2 + active as i32
}

/// Plays anim status `status` from keyframe `keyframe`.
pub fn set_animation(c: &mut Character, status: i32, keyframe: i32) {
    c.anim.status = status as u8;
    c.anim.time = keyframe << 12;
    c.anim.keyframe = keyframe as i16;
}

/// Its bones placed where it stands and its animation played for the frame, by `info`.
pub fn play_animation(w: &mut World, who: usize, info: anim::AnimInfo) {
    let delta_time = w.clock.delta_time;
    let data = w.data.clone();
    let super::Chars { list, models, .. } = &mut w.chars;
    let c = &mut list[who];
    if let Some(m) = models.kind_mut(c.kind)
        && let Some(file) = m.anim_file.clone()
    {
        let (rotation, translation) = maths::place(&data, c.position, c.rotation.map(|r| r as i32));
        m.bones.fit(1);
        let root = &mut m.bones.list[0];
        root.local = Transform { rotation, translation };
        root.fresh = 0;
        anim::play(&mut c.anim, &info, &Pose::of(&file), &mut m.bones, delta_time, &mut || 0);
    }
}

/// What `rate` (4.12 a second) comes to over this frame (the full product).
pub fn this_frame(delta_time: i32, rate: i32) -> i32 {
    ((delta_time as i64 * rate as i64) >> 12) as i32
}

/// Its speed moved toward `target` by `rate` (4.12 a second) over this frame, stopping there.
pub fn approach(c: &mut Character, delta_time: i32, rate: i32, target: i32) {
    let step = this_frame(delta_time, rate);
    let speed = c.move_speed;
    c.move_speed = if speed > target { speed.wrapping_sub(step).max(target) } else { speed.wrapping_add(step).min(target) };
}

/// A random number below `n`.
#[cfg_attr(feature = "compare", track_caller)]
pub fn roll(w: &mut World, n: i32) -> i32 {
    w.random.next_15_bits() % n
}

/// Its shape set to keyframe `k`'s.
pub fn set_shape(c: &mut Character, k: &ShapeKeyframe) {
    let s = &mut c.shape;
    s.top = k.top;
    s.bottom = k.bottom;
    s.height = k.height;
    s.eyes = k.offset_y;
    s.cylinder_x = k.cylinder_offset_x;
    s.cylinder_z = k.cylinder_offset_z;
    s.radius = k.radius;
    s.box_x = k.box_offset_x;
    s.box_z = k.box_offset_z;
    s.outer_radius = k.extent;
}

/// Whether the box (world places) shows on the screen (gfx/view.rs:455-487): its eight corners seen from the camera,
/// those in front (their depth over 4 in 1..=16382) spanning a screen box that reaches within the screen and 2 pixels
/// round it.
#[allow(clippy::too_many_arguments)]
pub fn box_on_screen(view: &View, min_x: i32, max_x: i32, min_y: i32, max_y: i32, min_z: i32, max_z: i32) -> bool {
    let rotation = view.world_to_view.rotation;
    let first = maths::rotate(&rotation, [min_x >> 4, min_y >> 4, min_z >> 4]);
    let back = view.world_to_screen_move();
    let at = Transform { rotation, translation: std::array::from_fn(|i| first[i].wrapping_add(back[i])) };
    let (mut left, mut right, mut top, mut bottom) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
    let size = |bit: i32, min: i32, max: i32| if bit != 0 { (max.wrapping_sub(min) >> 4) as i16 as i32 } else { 0 };
    for i in 0..8 {
        let corner = [size(i & 1, min_x, max_x), size(i & 2, min_y, max_y), size(i & 4, min_z, max_z)];
        let seen = view.see_view(at.apply(corner));
        let depth = (maths::depth(seen.view[2]) >> 2).wrapping_sub(1) as u32;
        if depth < 0x3FFE {
            right = right.max(seen.x);
            left = left.min(seen.x);
            bottom = bottom.max(seen.y);
            top = top.min(seen.y);
        }
    }
    let half_width = (view.screen.width / 2) as i32 + 2;
    let half_height = (view.screen.height / 2) as i32 + 2;
    !(right < -half_width || half_width < left || bottom < -half_height || half_height < top)
}

/// A story character put in control state `state` at its first step, stopped, not frozen, no reset asked
/// (common.rs:1127-1138).
pub fn set_control_state(c: &mut Character, state: i32) {
    c.npc.move_speed = 0;
    c.npc.reset_control_state = 0;
    c.npc.frozen = 0;
    c.npc.control_state = state;
    c.state_step = 0;
}

/// A story character's flag: its keyframe sound played.
const SOUND_PLAYED: i32 = 1 << 13;

/// Sounds played without falling off with distance.
const NO_FALLOFF: i32 = 2;

/// How loud the running map plays a character's `sound`, and its sound flags: 128, unless the map's own switch names
/// the sound (common.rs:1081-1101).
fn sound_loudness(map: &str, sound: i32) -> (i32, i32) {
    let quieter = match map {
        "map0_s01" | "map4_s01" => matches!(sound, 1368..=1370),
        "map2_s01" | "map3_s06" => matches!(sound, 1488 | 1496),
        "map6_s01" => matches!(sound, 1488 | 1496 | 1368..=1370),
        "map3_s04" | "map4_s04" | "map7_s00" => sound == 1639,
        "map3_s00" | "map5_s02" | "map5_s03" if sound == 1492 => return (255, NO_FALLOFF),
        "map6_s04" => match sound {
            1622 | 1638 => return (192, 0),
            _ => matches!(sound, 1620 | 1621 | 1631 | 1632),
        },
        "map7_s03" => match sound {
            1539 | 1674 | 1675 => return (32, 0),
            1622 => return (192, 0),
            _ => false,
        },
        _ => false,
    };
    (if quieter { 64 } else { 128 }, 0)
}

/// The character in place `who` plays `sound` once at its place while it plays anim status `anim`, from keyframe
/// `keyframe` on, as loud as the running map plays it; true when played now. Before that keyframe it may play again
/// (common.rs:1103-1124).
pub fn play_anim_sound(w: &mut World, s: &mut Services<'_>, who: usize, anim: i32, keyframe: i32, sound: i32) -> bool {
    let c = &mut w.chars.list[who];
    if c.anim.status as i32 != anim {
        return false;
    }
    if (c.anim.keyframe as i32) < keyframe {
        c.npc.flags &= !SOUND_PLAYED;
        return false;
    }
    if c.npc.flags & SOUND_PLAYED != 0 {
        return false;
    }
    let at = c.position;
    let (loudness, flags) = sound_loudness(&w.map.name, sound);
    requests::play_at(w, s, sound, at, loudness, flags);
    w.chars.list[who].npc.flags |= SOUND_PLAYED;
    true
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::{data, with_services, world};

    /// The control state set: stopped, not frozen, no reset asked, at its first step.
    #[test]
    fn control_state_set() {
        let mut c = Character::default();
        c.npc = super::super::Npc { move_speed: 9, reset_control_state: 1, frozen: 1, control_state: 2, ..Default::default() };
        c.state_step = 4;
        set_control_state(&mut c, 3);
        assert_eq!((c.npc.move_speed, c.npc.reset_control_state, c.npc.frozen, c.npc.control_state, c.state_step), (0, 0, 0, 3, 0));
    }

    /// The running maps' switch: the café's monster sounds quieter, the hospital's 1492 at full and without falloff,
    /// the amusement park's 1622 at 192; any other at 128.
    #[test]
    fn loudness_by_map() {
        assert_eq!(sound_loudness("map0_s01", 1369), (64, 0));
        assert_eq!(sound_loudness("map0_s01", 1371), (128, 0));
        assert_eq!(sound_loudness("map3_s00", 1492), (255, NO_FALLOFF));
        assert_eq!(sound_loudness("map6_s04", 1622), (192, 0));
        assert_eq!(sound_loudness("map0_s00", 1369), (128, 0));
    }

    /// A keyframe sound: not before its keyframe (the played mark cleared there), once from it on, again only after the
    /// keyframe fell back below; never in another animation.
    #[test]
    fn a_keyframe_sound_once() {
        let mut w = world(data());
        w.chars.list = vec![Character { kind: 28, used: true, ..Character::default() }];
        with_services(Path::new("/nonexistent"), |s| {
            let c = &mut w.chars.list[0];
            (c.anim.status, c.anim.keyframe) = (5, 3);
            c.npc.flags = SOUND_PLAYED;
            assert!(!play_anim_sound(&mut w, s, 0, 5, 4, 1353));
            assert_eq!(w.chars.list[0].npc.flags & SOUND_PLAYED, 0);
            w.chars.list[0].anim.keyframe = 4;
            assert!(play_anim_sound(&mut w, s, 0, 5, 4, 1353));
            assert!(!play_anim_sound(&mut w, s, 0, 5, 4, 1353), "once");
            assert!(!play_anim_sound(&mut w, s, 0, 7, 4, 1353), "another animation");
            w.chars.list[0].anim.keyframe = 2;
            assert!(!play_anim_sound(&mut w, s, 0, 5, 4, 1353));
            w.chars.list[0].anim.keyframe = 6;
            assert!(play_anim_sound(&mut w, s, 0, 5, 4, 1353), "again after falling back below");
        });
    }
}
