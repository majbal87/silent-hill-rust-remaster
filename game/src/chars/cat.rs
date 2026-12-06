// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The cat that jumps out of the school's locker and runs off (map1_s01 only). Its scripts set its control state: it
//! starts crouched to jump, jumps or runs, each from a set keyframe on the state's first step; it meows twice in each,
//! at keyframes that alternate between the two meows.
//!
//! Facts: the translation's actor/enemy/cat.rs. Fixed numbers, who decided them (the game's own, all): its keyframes,
//! its meow's sound, loudness and pitch range.

use engine::Services;
use engine::named::Value;

use super::enemy::{anim, play_animation, set_animation};
use super::{Character, KindState, npc};
use crate::World;
use crate::sound::requests;

/// Its name among the running map's characters.
const CHARACTER: &str = "cat";

/// Its control states: none (to be set up), crouched, jumping, running.
const NONE: u8 = 0;
const CROUCHED: u8 = 1;
const JUMPING: u8 = 2;
const RUNNING: u8 = 3;

/// Its animations: the jump, the run, crouching to jump.
const JUMP: i32 = 1;
const RUN: i32 = 2;
const CROUCH_TO_JUMP: i32 = 3;

/// Its meow and how loud it is.
const MEOW: i32 = 1447;
const LOUDNESS: i32 = 128;

/// Its own values: which meow of the pair comes next (0 the first, 1 the second).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cat {
    pub second_meow: u8,
}

/// Which meow of the pair comes next.
fn second_meow(c: &Character) -> u8 {
    match &c.kind_state {
        KindState::Cat(cat) => cat.second_meow,
        _ => 0,
    }
}

/// Its frame: set up when new (crouched, from keyframe 7, on the ground); on its control state's first step the jump
/// from keyframe 7 or the run from keyframe 23; its animation played. It meows (half loud, its pitch random from -7 to
/// 8) on reaching keyframes 20-22 then 25-27 of the jump, 29-31 then 36-38 of the others (cat.rs:53-83).
pub fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    let c = &mut w.chars.list[who];
    if c.control_state == NONE {
        c.control_state = CROUCHED;
        c.anim.status = anim(CROUCH_TO_JUMP, true) as u8;
        c.anim.time = 7 << 12;
        c.anim.alpha = 0;
        c.state_step = 0;
        c.anim.keyframe = 7;
        c.position[1] = 0;
        c.kind_state = KindState::Cat(Cat::default());
    }
    if c.state_step == 0 {
        match c.control_state {
            JUMPING => set_animation(c, anim(JUMP, true), 7),
            RUNNING => set_animation(c, anim(RUN, true), 23),
            _ => {}
        }
        c.state_step = c.state_step.wrapping_add(1);
    }
    let table = npc::table_named(w, CHARACTER).unwrap_or_else(|| panic!("the running map {} holds no cat", w.map.name));
    let info = w.chars.map_anims[table][w.chars.list[who].anim.status as usize];
    play_animation(w, who, info);
    let c = &w.chars.list[who];
    let keyframe = c.anim.time >> 12;
    let second = second_meow(c);
    let [first, last] = if c.anim.status as i32 == anim(JUMP, true) { [20, 25] } else { [29, 36] };
    let from = if second != 0 { last } else { first };
    if (keyframe.wrapping_sub(from) as u32) < 3 {
        let at = c.position;
        let pitch = (w.random.next_15_bits() % 16 - 7) as i8;
        requests::play_pitched_at(w, s, MEOW, at, LOUDNESS, pitch);
        w.chars.list[who].kind_state = KindState::Cat(Cat { second_meow: second ^ 1 });
    }
}

/// Its values on the named line.
pub(super) fn named(st: &Cat, put: &mut dyn FnMut(&str, Value)) {
    put("cat.second_meow", Value::Int(st.second_meow as i64));
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::{data, with_services, world};
    use crate::records::maps::CharacterAnim;

    fn with_cat() -> World {
        let mut d = data();
        d.maps.maps[0].anim_tables = vec![vec![CharacterAnim::default(); 10]];
        d.maps.maps[0].anim_characters = vec![CHARACTER.into()];
        let mut w = world(d);
        crate::chars::load_map_anims(&mut w);
        w.chars.list = vec![Character { kind: 30, used: true, position: [0, 4096, 0], ..Character::default() }];
        w
    }

    fn run(w: &mut World) {
        with_services(Path::new("/nonexistent"), |s| update(w, s, 0));
    }

    /// Set up crouched on the ground from keyframe 7, it stays until its script jumps it from keyframe 7 or runs it
    /// from keyframe 23, once, on the state's first step.
    #[test]
    fn set_up_and_told_to_jump_or_run() {
        let mut w = with_cat();
        run(&mut w);
        let c = &w.chars.list[0];
        assert_eq!((c.control_state, c.anim.status as i32, c.anim.time, c.position[1], c.state_step), (CROUCHED, anim(CROUCH_TO_JUMP, true), 7 << 12, 0, 1));
        for (state, status, keyframe) in [(JUMPING, JUMP, 7), (RUNNING, RUN, 23)] {
            let c = &mut w.chars.list[0];
            (c.control_state, c.state_step) = (state, 0);
            run(&mut w);
            let c = &w.chars.list[0];
            assert_eq!((c.anim.status as i32, c.anim.time, c.state_step), (anim(status, true), keyframe << 12, 1));
        }
    }

    /// The meows alternate: the first at keyframes 20-22 of the jump, the second at 25-27; each draws its pitch.
    #[test]
    fn meows_in_turn() {
        let mut w = with_cat();
        run(&mut w);
        let c = &mut w.chars.list[0];
        (c.control_state, c.state_step) = (JUMPING, 1);
        c.anim.status = anim(JUMP, true) as u8;
        let seed = w.random.seed;
        for (keyframe, second, draws) in [(19, 0, false), (20, 1, true), (21, 1, false), (25, 0, true), (28, 0, false)] {
            let before = w.random.seed;
            w.chars.list[0].anim.time = keyframe << 12;
            run(&mut w);
            assert_eq!(second_meow(&w.chars.list[0]), second, "keyframe {keyframe}");
            assert_eq!(w.random.seed != before, draws, "keyframe {keyframe}");
        }
        assert_ne!(w.random.seed, seed);
    }
}
