// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Harry hurt (decisions STALKER, SOUNDREQ, HARRYFRAME; translation actor/player/damage.rs): the attack that hit him
//! puts him in a damage, grab or death state by the attack and the side it came from; the damage comes off his health
//! (twice in map0_s00, by the difficulty elsewhere), with its sound and the controller's rumble; at no health he dies.
//!
//! A new hit also puts his weapon back to the one equipped (a hold or a second tap ends; the rock drill's motor
//! stops unless it drills), and once it puts him in a hurt state his attack ends (damage.rs:169-174, :259-262).

use engine::Services;

use super::logic::{DAMAGED, UNK_2, difficulty, st};
use super::map_side::reset_collision_box;
use super::{Harry, set_state};
use crate::combat::{self, weapons::{attack, step_motor_sounds}};
use crate::{World, input, maths, sound};

/// The attack that kills at once (damage.rs:39-40).
const INSTANT_KILL: i32 = 47;

/// His flags cleared when he is hurt (damage.rs:42-44).
const UNK_9: i32 = 1 << 9;
const UNK_12: i32 = 1 << 12;

/// The sounds of being hurt (by the attack's kind of hurt sound), at an eighth of the volume (damage.rs:46-49).
const HURT_SOUND: i32 = 1326;
const HURT_VOLUME: i32 = 32;

/// The map where Harry takes double damage (map 0, map0_s00; damage.rs:51-52).
const MAP0_S00: i32 = 0;

/// The sound of being hurt by attack `hit` (none: -1), by its attack kind's hurt sound pick (damage.rs:63-70).
fn hurt_sound(w: &World, hit: i32) -> i32 {
    if hit == -1 {
        return HURT_SOUND;
    }
    match w.data.tables3d.attack_kinds[hit as usize].hurt_sound {
        2 => HURT_SOUND + 1,
        4 => HURT_SOUND + 2,
        5 => HURT_SOUND + 3,
        _ => HURT_SOUND,
    }
}

/// Puts Harry in the state the attack that hit him calls for, then takes its damage off his health (damage.rs:59-151);
/// nothing while his control or the damage is off.
pub(super) fn receive_damage(w: &mut World, s: &mut Services<'_>) {
    let hit = w.harry.attack_received;
    let hurt_sound = hurt_sound(w, hit);
    if w.harry.control_disabled || w.harry.damage_disabled {
        w.harry.damage = 0;
        return;
    }
    match w.harry.state {
        // Falling, thrown, getting up, released from being pinned: no new hit.
        3 | 4 | 41 | 42 | 45 | 46 | 49 | 50 => {}
        st::DEATH | st::INSTANT_DEATH => return,
        // Held by an enemy or on the floor: the damage's sound once, the rumble.
        10 | 13 | 14 | 15 | 32 | 33 | 39 | 40 | 47 | 48 => {
            if w.harry.damage != 0 && w.harry.flags & DAMAGED == 0 {
                w.harry.flags |= DAMAGED;
                let at = w.harry.position;
                sound::requests::play_at(w, s, hurt_sound, at, HURT_VOLUME, 0);
                w.harry.step_loudness = 64;
            }
            if w.harry.damage == 0 {
                w.harry.flags &= !DAMAGED;
            }
            crate::input::feel::because(w, crate::input::feel::Cause::Grabbed); // the controller feel's note
            input::rumble_medium(w);
        }
        // Already hurt: no push; the instant kill still kills, two attacks do no damage.
        7 | 16..=28 | 35 | 37 | 38 => {
            let h = &mut w.harry;
            h.hit_push = [0; 3];
            if hit == INSTANT_KILL {
                h.shape.outer_radius = 0;
                set_state(h, st::INSTANT_DEATH);
                return;
            }
            if (68..70).contains(&hit) {
                h.damage = 0;
            }
        }
        _ => {
            if !take_hit(w, s) {
                return;
            }
        }
    }
    let h = &mut w.harry;
    if h.state == st::DEATH {
        h.damage = 0;
        h.hit_push = [0; 3];
        return;
    }
    if h.damage != 0 {
        h.flags &= !UNK_2;
        if h.flags & DAMAGED == 0 {
            let at = h.position;
            sound::requests::play_at(w, s, hurt_sound, at, HURT_VOLUME, 0);
            w.harry.flags |= DAMAGED;
            w.harry.step_loudness = 0x40;
        }
        if w.save.map == MAP0_S00 {
            let h = &mut w.harry;
            h.health = h.health.wrapping_sub(h.damage.wrapping_mul(2));
        } else {
            let difficulty = difficulty(w);
            let h = &mut w.harry;
            match difficulty {
                -1 => h.damage = h.damage.wrapping_mul(3) >> 2,
                1 => h.damage = h.damage.wrapping_mul(6) >> 2,
                _ => {}
            }
            h.health = h.health.wrapping_sub(h.damage);
        }
        let h = &mut w.harry;
        if h.health < 0 {
            h.health = -1;
            h.dead = true;
        }
        let damage = h.damage;
        input::hurt(w, damage);
        w.harry.damage = 0;
    }
    let h = &mut w.harry;
    let stays = matches!(h.state, st::DEATH | st::UNK_36 | st::PINNED_FRONT | st::PINNED_BACK | st::ON_FLOOR_FRONT | st::ON_FLOOR_BEHIND);
    if h.health <= 0 && !stays && !h.walk_run_change {
        h.attacker = -1;
        w.save.health_saturation = 0;
        h.holders = [-1; 4];
        let dying = if h.attack_received == 66 { st::UNK_36 } else { st::DEATH };
        set_state(h, dying);
    }
}

/// A new hit while Harry is free (damage.rs:157-264): (one kept from a walk-run change first) his target dropped, his
/// weapon back to the one equipped, and the state by the attack and the side it came from (`toward`: where the
/// attacker faces, relative to him); hurt, his attack ends. False when the damage is not applied this frame (kept for
/// after a walk-run change, or an instant kill).
fn take_hit(w: &mut World, s: &mut Services<'_>) -> bool {
    if w.harry.walk_run_change {
        w.harry.previous_hit = w.harry.attack_received;
        return false;
    }
    let h = &mut w.harry;
    if h.previous_hit != -1 {
        h.attack_received = h.previous_hit;
        h.previous_hit = -1;
    }
    let hit = h.attack_received;
    if hit <= 0 {
        return true;
    }
    h.target = None;
    let equipped = w.save.equipped_weapon as i32;
    w.items.weapon.attack = if equipped == 0 { attack::NONE as i8 } else { (equipped - 128) as i8 };
    if w.items.weapon.attack as i32 == attack::ROCK_DRILL {
        step_motor_sounds(w, Some(s), attack::ROCK_DRILL, 3);
    }
    let h = &mut w.harry;
    if (st::FALL_FORWARD..st::UNK_7).contains(&h.state) {
        reset_collision_box(&mut h.shape);
    }
    // The attacker's heading (a character outside the list faces 0).
    let facing_of = |w: &World, who: i32| usize::try_from(who).ok().and_then(|i| w.chars.list.get(i)).map_or(0, |c| c.rotation[1]);
    let mut toward = facing_of(w, w.harry.attacker) as u16;
    let h = &w.harry;
    if (64..66).contains(&hit) {
        toward = toward.wrapping_sub(1024);
    } else if hit == 69 {
        toward = 1024;
    } else if hit == 68 {
        toward = h.hit_push[1] as u16;
    }
    let toward = ((toward as i32 - h.rotation[1] as i32 + 4096) & 4095) as u16 as i32;
    let from_front = (1024..3072).contains(&toward);
    let first_facing = facing_of(w, 0);
    let turn_to = |h: &mut Harry, angle: i16| {
        h.heading_offset = maths::shortest_turn(h.rotation[1] as i32, angle as i32);
    };
    let h = &mut w.harry;
    match hit {
        67 => set_state(h, st::UNK_7),
        63 => {
            h.speed = 6144;
            turn_to(h, first_facing);
            set_state(h, if from_front { st::THROWN_FRONT } else { st::THROWN_BACK });
        }
        60 | 62 => {
            h.damage = 10 << 12;
            set_state(h, st::DAMAGE_HEAD);
        }
        41 | 42 => set_state(h, st::DAMAGE_HEAD),
        // A grab: the leg grab (49), the pinning (54), the torso grab (56), the neck (66).
        49 | 54 | 56 | 66 => {
            let (slot, grabbed) = if from_front {
                (0, [st::PINNED_FRONT_START, st::GRAB_TORSO_FRONT, st::GRAB_LEGS_FRONT, st::GRAB_NECK_FRONT])
            } else {
                (1, [st::PINNED_BACK_START, st::GRAB_TORSO_BACK, st::GRAB_LEGS_BACK, st::GRAB_NECK_BACK])
            };
            h.holders[slot] = h.attacker;
            let state = match hit {
                54 => Some(grabbed[0]),
                56 => Some(grabbed[1]),
                49 => Some(grabbed[2]),
                66 => Some(grabbed[3]),
                _ => None,
            };
            if let Some(state) = state {
                set_state(h, state);
            }
        }
        INSTANT_KILL => {
            h.health = -1;
            h.shape.outer_radius = 0;
            set_state(h, st::INSTANT_DEATH);
            return false;
        }
        // Hurt from a side (69 and 68 also push him).
        40 | 43 | 44 | 45 | 46 | 48 | 50 | 52 | 57 | 58 | 59 | 61 | 64 | 65 | 68 | 69 => {
            if hit == 69 {
                h.speed = 6553;
                turn_to(h, 1024);
            }
            if hit == 68 {
                h.speed = 16384;
                let push = h.hit_push[1] as i16;
                turn_to(h, push);
            }
            let state = match toward {
                512..=1535 => 26,
                1536..=2559 => 24,
                2560..=3583 => 25,
                _ => 23,
            };
            set_state(h, state);
        }
        53 => set_state(h, if toward < 2047 { 27 } else { 28 }),
        _ => {}
    }
    if h.state as u32 >= st::FALL_FORWARD as u32 {
        h.idle_time = 0;
        h.aim.flex_toward = 0;
        h.flags &= !UNK_12;
        h.aiming = 0;
        h.flags &= !UNK_9;
        w.combat.harry.phase = combat::OVER;
    }
    true
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::logic::testing::harry_data;
    use super::*;
    use crate::chars::testing::{with_services, world};

    /// The stalker's claw (attack 48) from behind him in map0_s00 (damage.rs:157-264, :120-151): he is hurt from the back
    /// (state 23), the hit's 5 points of damage come off twice (map0_s00), the damage spent; a second claw while hurt
    /// takes 5 more twice, no new state.
    #[test]
    fn a_hit_and_its_damage() {
        let mut w = world(harry_data());
        with_services(Path::new("/nonexistent"), |s| super::super::reset_state(&mut w, s));
        w.harry.health = 100 << 12;
        (w.harry.attack_received, w.harry.damage, w.harry.attacker) = (48, 5 << 12, -1);
        with_services(Path::new("/nonexistent"), |s| receive_damage(&mut w, s));
        assert_eq!((w.harry.state, w.harry.health, w.harry.damage), (23, 90 << 12, 0));
        assert_ne!(w.harry.flags & DAMAGED, 0);
        w.harry.damage = 5 << 12;
        with_services(Path::new("/nonexistent"), |s| receive_damage(&mut w, s));
        assert_eq!((w.harry.state, w.harry.health), (23, 80 << 12));
    }

    /// A hit while he holds the handgun's attack: his weapon back to the one equipped (the handgun's tap), and hurt,
    /// his attack over and his aim's turn dropped.
    #[test]
    fn a_hit_ends_his_attack() {
        let mut w = world(harry_data());
        with_services(Path::new("/nonexistent"), |s| super::super::reset_state(&mut w, s));
        w.harry.health = 100 << 12;
        w.save.equipped_weapon = 160;
        (w.items.weapon.attack, w.combat.harry.phase, w.harry.aim.flex_toward) = (42, 2, 300);
        (w.harry.attack_received, w.harry.damage, w.harry.attacker) = (48, 5 << 12, -1);
        with_services(Path::new("/nonexistent"), |s| receive_damage(&mut w, s));
        assert_eq!((w.items.weapon.attack, w.combat.harry.phase, w.harry.aim.flex_toward), (32, combat::OVER, 0));
    }

    /// The grab (attack 49) from the front puts him in the legs' grab, the grabbing character held in front; at no
    /// health he dies (state 8), the holders cleared.
    #[test]
    fn a_grab_then_death() {
        let mut w = world(harry_data());
        with_services(Path::new("/nonexistent"), |s| super::super::reset_state(&mut w, s));
        w.harry.health = 4 << 12;
        (w.harry.attack_received, w.harry.attacker, w.harry.rotation[1]) = (49, 3, 2048);
        with_services(Path::new("/nonexistent"), |s| receive_damage(&mut w, s));
        assert_eq!((w.harry.state, w.harry.holders[0]), (st::GRAB_LEGS_FRONT, 3));
        w.harry.damage = 3 << 12;
        with_services(Path::new("/nonexistent"), |s| receive_damage(&mut w, s));
        assert_eq!((w.harry.state, w.harry.health, w.harry.holders[0]), (st::DEATH, -1, -1));
        assert!(w.harry.dead);
    }

    /// A hit of 100 (damage.rs:120-133): outside map0_s00 it takes 75 on easy, 100 on normal, 150 on hard; in map0_s00
    /// twice the hit, 200, at any difficulty.
    #[test]
    fn damage_by_difficulty() {
        for (map, difficulty, taken) in [(1, -1, 75), (1, 0, 100), (1, 1, 150), (0, -1, 200), (0, 0, 200), (0, 1, 200)] {
            let mut w = world(harry_data());
            with_services(Path::new("/nonexistent"), |s| super::super::reset_state(&mut w, s));
            (w.save.map, w.save.difficulty, w.harry.health) = (map, difficulty, 1000 << 12);
            (w.harry.attack_received, w.harry.damage, w.harry.attacker) = (48, 100 << 12, -1);
            with_services(Path::new("/nonexistent"), |s| receive_damage(&mut w, s));
            assert_eq!(w.harry.health, (1000 - taken) << 12, "map {map}, difficulty {difficulty}");
        }
    }

    /// With his control off no hit lands and the damage is dropped.
    #[test]
    fn no_damage_with_control_off() {
        let mut w = world(harry_data());
        w.harry.health = 100 << 12;
        (w.harry.control_disabled, w.harry.attack_received, w.harry.damage) = (true, 48, 5 << 12);
        with_services(Path::new("/nonexistent"), |s| receive_damage(&mut w, s));
        assert_eq!((w.harry.state, w.harry.health, w.harry.damage), (0, 100 << 12, 0));
    }

    /// The hurt sound by the attack kind's pick (damage.rs:63-70): the claw (48) picks 2, the next sound; the grab (49)
    /// picks 5, the fourth; the held grab (50) picks 0, the first; no attack, the first.
    #[test]
    fn hurt_sound_by_the_attack_kind() {
        let w = world(harry_data());
        let sounds = [48, 49, 50, -1].map(|hit| hurt_sound(&w, hit));
        assert_eq!(sounds, [HURT_SOUND + 1, HURT_SOUND + 3, HURT_SOUND, HURT_SOUND]);
    }
}
