// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The body in the school's locker (map1_s03 only): hidden until the locker is opened (story flag 105), then hanging in
//! it, and once it has fallen out (story flag 106) lying on the floor, where it blocks Harry's way: a cylinder a third of
//! a metre wide off its feet, turned with it.
//!
//! Facts: the translation's actor/enemy/locker_dead_body.rs. Fixed numbers, who decided them (the game's own, all): the
//! two story flags, its keyframe, its cylinder.

use engine::Services;

use super::enemy::{anim, play_animation, q12, set_animation};
use super::npc;
use crate::World;
use crate::physics::movement::turn_shape_offsets;
use crate::physics::{STATE_IGNORE, STATE_NPC};

/// Its name among the running map's characters.
const CHARACTER: &str = "locker_dead_body";

/// The story flags: the locker opened, the body fallen out.
const LOCKER_OPENED: i32 = 105;
const BODY_FALLEN: i32 = 106;

/// Its animations: hanging in the locker, set up, lying on the floor.
const HANGING: i32 = 1;
const SET_UP: i32 = 2;
const LYING: i32 = 3;

/// Its frame (locker_dead_body.rs:35-71): set up when new (on the ground); unseen and not in the way until the locker is
/// opened; then seen, hanging (not in the way) until it has fallen, then lying from keyframe 16, in the way; its animation
/// played, its collision shape set.
pub fn update(w: &mut World, _s: &mut Services<'_>, who: usize) {
    let (opened, fallen) = (w.save.story_flag(LOCKER_OPENED), w.save.story_flag(BODY_FALLEN));
    let c = &mut w.chars.list[who];
    if c.control_state == 0 {
        c.anim.alpha = 0;
        set_animation(c, anim(SET_UP, true), 0);
        c.control_state = c.control_state.wrapping_add(1);
        c.position[1] = 0;
    }
    if !opened {
        c.anim.visible = false;
        c.shape.state = STATE_IGNORE;
        return;
    }
    c.anim.visible = true;
    if !fallen {
        if c.anim.status as i32 == anim(SET_UP, true) {
            c.anim.status = anim(HANGING, true) as u8;
        }
        c.shape.state = STATE_IGNORE;
    } else {
        set_animation(c, anim(LYING, true), 16);
        c.shape.state = STATE_NPC;
    }
    let table = npc::table_named(w, CHARACTER).unwrap_or_else(|| panic!("the running map {} holds no locker body", w.map.name));
    let info = w.chars.map_anims[table][w.chars.list[who].anim.status as usize];
    play_animation(w, who, info);
    let data = w.data.clone();
    let c = &mut w.chars.list[who];
    let s = &mut c.shape;
    s.top = q12(-0.3) as i16;
    s.cylinder_x = q12(0.06) as i16;
    s.cylinder_z = q12(0.93) as i16;
    s.bottom = 0;
    s.height = 0;
    s.eyes = 0;
    s.box_x = 0;
    s.box_z = 0;
    s.outer_radius = 0;
    s.radius = q12(0.33) as i16;
    turn_shape_offsets(&data, c);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::{data, with_services, world};
    use crate::chars::{Character, load_map_anims};
    use crate::records::maps::CharacterAnim;

    fn with_body() -> World {
        let mut d = data();
        d.maps.maps[0].anim_tables = vec![vec![CharacterAnim::default(); 8]];
        d.maps.maps[0].anim_characters = vec![CHARACTER.into()];
        let mut w = world(d);
        load_map_anims(&mut w);
        w.chars.list = vec![Character { kind: 31, used: true, position: [0, 4096, 0], ..Character::default() }];
        w
    }

    fn run(w: &mut World) {
        with_services(Path::new("/nonexistent"), |s| update(w, s, 0));
    }

    /// Hidden and not in the way, on the ground, until the locker is opened; hanging and not in the way until it has
    /// fallen; then lying from keyframe 16, in the way, its cylinder a third of a metre wide, its offsets turned with it.
    #[test]
    fn its_three_stages() {
        let mut w = with_body();
        run(&mut w);
        let c = &w.chars.list[0];
        assert_eq!((c.anim.visible, c.shape.state, c.position[1], c.anim.status as i32), (false, STATE_IGNORE, 0, anim(SET_UP, true)));
        w.save.set_story_flag(LOCKER_OPENED);
        run(&mut w);
        let c = &w.chars.list[0];
        assert_eq!((c.anim.visible, c.shape.state, c.anim.status as i32), (true, STATE_IGNORE, anim(HANGING, true)));
        w.save.set_story_flag(BODY_FALLEN);
        run(&mut w);
        let c = &w.chars.list[0];
        assert_eq!((c.anim.visible, c.shape.state, c.anim.status as i32, c.anim.time), (true, STATE_NPC, anim(LYING, true), 16 << 12));
        assert_eq!((c.shape.top, c.shape.radius, c.shape.cylinder_x, c.shape.cylinder_z), (-1228, 1351, 245, 3809));
    }
}
