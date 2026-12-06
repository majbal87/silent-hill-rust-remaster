// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The little Incubus (map7_s03): the little one of the ending with the vial found, a character that only plays its animation,
//! with two bones (1 and 7) that grow in from nothing over its first 8 seconds, easing out (a quarter turn of a sine).
//!
//! Its time is the character's own (the game keeps one; there is one at a time).
//!
//! What changed from the original, and why: the time shifted up by 12 bits no longer fitted in the console's 32 bits after
//! 12.8 seconds and the growth wrapped (it would flicker inside out while it stands there). Fixed in 64 bits (the growth stays at
//! its 1.0). Listed.
//!
//! Facts: the translation's actor/enemy/little_incubus.rs.

use engine::Services;

use super::enemy::{anim, q12, set_animation, this_frame};
use super::{Character, KindState, incubus};
use crate::World;
use crate::anim::Pose;
use crate::maths::{self, Transform};
use crate::physics::movement::scale_bone;

/// Its control states: none (to be set up), playing.
const NONE: u8 = 0;
const PLAYING: u8 = 1;

/// The bones that grow in.
const GROWING_BONES: [usize; 2] = [1, 7];

impl Character {
    fn little_time(&self) -> i32 {
        match &self.kind_state {
            KindState::Incubus(st) => st.timer,
            _ => 0,
        }
    }

    fn set_little_time(&mut self, t: i32) {
        self.kind_state = KindState::Incubus(incubus::Incubus { timer: t, ..incubus::Incubus::default() });
    }
}

/// Its frame: set up when new (animation 1 playing from keyframe 0, its time from 0); its time on by this frame; its growth (its
/// time over 80, at most 1.0) eased by a sine; placed, its animation played, bones 1 and 7 scaled by the eased growth.
pub(super) fn update(w: &mut World, _s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    let table = super::npc::table_named(w, "little_incubus");
    let data = std::sync::Arc::clone(&w.data);
    let super::Chars { list, models, map_anims, .. } = &mut w.chars;
    let c = &mut list[who];
    if c.control_state == NONE {
        c.anim.alpha = 0;
        c.control_state = PLAYING;
        c.state_step = 0;
        set_animation(c, anim(1, true), 0);
        c.set_little_time(0);
    }
    let time = c.little_time().wrapping_add(this_frame(delta_time, q12(10.0)));
    c.set_little_time(time);
    let growth = (((time as i64) << 12) / q12(80.0) as i64).min(q12(1.0) as i64) as i32;
    let scale = maths::sin(&data, growth >> 2);
    let Some(m) = models.kind_mut(c.kind) else { return };
    let (rotation, translation) = maths::place(&data, c.position, c.rotation.map(|r| r as i32));
    m.bones.fit(1);
    m.bones.list[0].local = Transform { rotation, translation };
    m.bones.list[0].fresh = 0;
    let Some(info) = table.and_then(|t| map_anims.get(t)).and_then(|t| t.get(c.anim.status as usize)).copied() else { return };
    let Some(file) = m.anim_file.clone() else { return };
    crate::anim::play(&mut c.anim, &info, &Pose::of(&file), &mut m.bones, delta_time, &mut || 0);
    for bone in GROWING_BONES {
        scale_bone(&mut m.bones, bone, scale, scale, scale);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use super::*;
    use crate::chars::testing::{anim as test_anim, data, with_services, world};
    use crate::chars::KindModel;

    /// The time counts at 10 a second: 8 seconds to full growth; past 12.8 seconds it stays full.
    #[test]
    fn grows_to_one_and_stays() {
        let mut w = world(data());
        let anim = Arc::new(test_anim());
        let mut m = KindModel::default();
        (m.kind, m.anim_file) = (41, Some(Arc::clone(&anim)));
        crate::anim::init_bones(&anim, &mut m.bones);
        m.skeleton.init(24);
        w.chars.models.kinds.push(m);
        w.chars.list = vec![Character { kind: 41, used: true, ..Character::default() }];
        for _ in 0..30 * 20 {
            with_services(Path::new("/nonexistent"), |s| update(&mut w, s, 0));
        }
        let c = &w.chars.list[0];
        assert_eq!(c.control_state, PLAYING);
        assert!(c.little_time() > q12(180.0));
        let growth = (((c.little_time() as i64) << 12) / q12(80.0) as i64).min(q12(1.0) as i64) as i32;
        assert_eq!(growth, 4096);
    }
}
