// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The larvae: small Twinfeelers that crawl about the pit until the place's script wakes the kind's own update. Each has a kind by its spawn's
//! state step (18 to 20): its size, height, tilt and heading; it crawls, 1 health; a hit kills it; alive it cries now and then; at the
//! end of its death, unless Harry aims at it, it is gone and counted killed.
//!
//! Facts: the translation's actor/enemy/twinfeeler.rs:1725-1799.
//!
//! Fixed numbers, who decided them (the game's own, all): the tables below, the cries' timing and loudness. The game's first frame reads its
//! height past its table (a bug of the original, with the spawn's step before it is reduced): here it reads its own, on that frame too.

use engine::Services;

use super::{CRAWL, NONE, mul};
use crate::World;
use crate::anim::{self as animation, Pose};
use crate::chars::enemy::{self, q12};
use crate::chars::{mark_enemy_killed, npc};
use crate::maths;
use crate::physics::movement::scale_bone;
use crate::physics::{STATE_IGNORE, STATE_NPC};

/// By kind: its size (4.12), height, tilt and heading.
const SCALES: [i32; 4] = [614, 1228, 819, 0];
const HEIGHTS: [i32; 4] = [-62, -409, -696, 0];
const TILTS: [i16; 4] = [0, -91, 80, 0];
const HEADINGS: [i16; 4] = [1877, -1365, 341, 0];

/// The spawn's step of the first kind.
const FIRST_KIND_STEP: u8 = 18;

/// Its animations: dying, its crawl, the end of its death.
const DEATH_START: i32 = 7;
const LARVA_CRAWL: i32 = 6;
const LARVA_DEATH_END: i32 = 20;

/// Its two cries, and how loud (half).
const LARVA_CRY: i32 = 1552;
const LARVA_CRY_2: i32 = 1553;
const CRY_LOUDNESS: i32 = 128;

/// A larva's frame (twinfeeler.rs:1725-1799).
pub(super) fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    let c = &mut w.chars.list[who];
    let kind = if c.control_state == NONE { c.state_step.wrapping_sub(FIRST_KIND_STEP) } else { c.state_step } as usize;
    c.position[1] = HEIGHTS.get(kind).copied().unwrap_or(0);
    if c.control_state == NONE {
        c.control_state = CRAWL;
        enemy::set_animation(c, enemy::anim(LARVA_CRAWL, true), 163);
        c.health = 1;
        c.anim.alpha = 0;
        c.shape.state = STATE_NPC;
        c.state_step = kind as u8;
        c.rotation[0] = TILTS.get(kind).copied().unwrap_or(0);
        c.rotation[1] = HEADINGS.get(kind).copied().unwrap_or(0);
    }

    let full = if c.state_step == 1 { q12(0.75) } else { q12(1.0) };
    let [x, y, z] = c.position;
    let shade = w.light.shade_at(x, y, z) as i32;
    let c = &mut w.chars.list[who];
    c.fade = (full.wrapping_sub(shade * 16) as i16).clamp(0, q12(1.0) as i16);

    if c.health > 0 && c.damage > 0 {
        c.health = 0;
        c.anim.status = enemy::anim(DEATH_START, false) as u8;
    }
    if c.health > 0 && c.twinfeeler().cry_timer == 0 {
        let cry = if w.random.next_15_bits() % 4 != 0 { LARVA_CRY_2 } else { LARVA_CRY };
        let at = w.chars.list[who].position;
        crate::sound::requests::play_at(w, s, cry, at, CRY_LOUDNESS, 0);
        let timer = w.random.next_15_bits() % 3276 + q12(1.0);
        w.chars.list[who].twinfeeler_mut().cry_timer = timer;
    } else {
        let delta_time = w.clock.delta_time;
        let t = c.twinfeeler_mut();
        t.cry_timer = t.cry_timer.wrapping_sub(delta_time);
        if t.cry_timer < 0 {
            t.cry_timer = 0;
        }
    }
    let c = &w.chars.list[who];
    if c.anim.status as i32 == enemy::anim(LARVA_DEATH_END, true) && c.health == 0 && w.harry.target != Some(c.id) {
        let c = &mut w.chars.list[who];
        c.health = -1;
        c.shape.state = STATE_IGNORE;
        mark_enemy_killed(w, who);
    }

    place_and_play(w, who);
    let c = &mut w.chars.list[who];
    let scale = SCALES.get(c.state_step as usize).copied().unwrap_or(0);
    let kind = c.kind;
    let mut bone = None;
    if let Some(model) = w.chars.models.kind_mut(kind) {
        scale_bone(&mut model.bones, 0, scale, scale, scale);
        model.bones.fit(12);
        bone = Some(model.bones.world(11));
    }
    let c = &mut w.chars.list[who];
    c.shape.height = 0;
    c.shape.bottom = 0;
    c.shape.cylinder_z = 0;
    c.shape.cylinder_x = 0;
    c.shape.radius = 0;
    let [x, y, z] = bone.map_or([0; 3], |b| b.apply([64, 89, 0]));
    c.shape.top = mul(y << 4, scale) as i16;
    c.shape.eyes = (c.shape.top as i32 + q12(0.03)) as i16;
    c.shape.box_x = mul(c.position[0].wrapping_sub(x << 4), scale) as i16;
    c.shape.box_z = mul(c.position[2].wrapping_sub(z << 4), scale) as i16;
    c.shape.outer_radius = q12(0.05) as i16;
}

/// Its bones placed and its animation played.
fn place_and_play(w: &mut World, who: usize) {
    let table = npc::table_named(w, "twinfeeler");
    let delta_time = w.clock.delta_time;
    let data = std::sync::Arc::clone(&w.data);
    let crate::chars::Chars { list, models, map_anims, .. } = &mut w.chars;
    let c = &mut list[who];
    let Some(m) = models.kind_mut(c.kind) else { return };
    let (rotation, translation) = maths::place(&data, c.position, c.rotation.map(|r| r as i32));
    m.bones.fit(1);
    let root = &mut m.bones.list[0];
    root.local = maths::Transform { rotation, translation };
    root.fresh = 0;
    let Some(info) = table.and_then(|t| map_anims.get(t)).and_then(|t| t.get(c.anim.status as usize)).copied() else { return };
    let Some(file) = m.anim_file.clone() else { return };
    animation::play(&mut c.anim, &info, &Pose::of(&file), &mut m.bones, delta_time, &mut || 0);
}
