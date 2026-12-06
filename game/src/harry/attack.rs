// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Harry's attack each frame (translation actor/player/attack.rs, Version 2's copy), after he is drawn: where it comes
//! from (his right foot, or his right hand once he aims), the motor weapons' exhaust while their power lasts, which way
//! it goes (a gun at its target or straight ahead, a gun's muzzle flash while it fires; a blow from the weapon's point
//! in his hand toward where the attack is), the Hyper Blaster's and the motor weapons' beams, then the attack itself
//! (`combat::start_harry_attack`): a gun fires from where the attack came from last frame, along the aim held from
//! its last shot when there is one.
//!
//! The beams are drawn by the hand-over (effects/beams.rs): the attack leaves where each starts and goes (`Beam`), the
//! Hyper Blaster's cut where a ray from its muzzle first meets something (Harry left out), cast here at the point of the
//! step where the game's drawing of it casts it (Version 1's maps/particles.rs:2183-2207).
//!
//! The fixed numbers, and who decided them: the foot's point and each weapon's point by its reach, the flash's tilt
//! kept within 33.75 and 146.25 degrees, the Hyper Blaster's muzzle and the keyframes its beam and the motor weapons'
//! beams show from: the game's. The original left the hand's point as it was for an attack with none (none reaches
//! there): here the hand's origin.

use engine::Services;

use super::aim::place_of;
use super::{FIRST_GUN, lower, state, upper};
use crate::combat::{self, weapons::attack};
use crate::effects::gunfire::{self, Shooter};
use crate::maths::{self, Vector};
use crate::World;

/// Harry's bones the attack comes from.
const LEFT_HAND: usize = 6;
const RIGHT_HAND: usize = 10;
const RIGHT_FOOT: usize = 17;

/// The attacks from his right foot (no weapon, the kick, the stomp).
const FOOT_ATTACKS: [i32; 3] = [attack::NONE, attack::KICK, attack::STOMP];

/// His state's end of the hurt and grab states.
const LAST_HURT_STATE: i32 = 51;

/// Harry's upper body aims the handgun from this status on (the aim's, active).
const AIMING_STATUS: i32 = 28 << 1 | 1;

/// The tilt his gun's muzzle flash is drawn at stays within 33.75 and 146.25 degrees.
const FLASH_TILT_MIN: i16 = 384;
const FLASH_TILT_MAX: i16 = 1664;

/// The map whose drawing of the beams is empty (map0_s00's copy of the game's particle drawing).
const FIRST_MAP: &str = "map0_s00";

/// The motor weapons' speed above which their exhaust puffs every frame (3.17 metres a second).
const EXHAUST_EVERY_FRAME: i32 = 13000;

/// A beam the hand-over draws this frame (places in 4096ths of a metre): the Hyper Blaster's from its muzzle along
/// `along` (the attack's reach on its heading and tilt; a quad each 16th of it), `quads` quads, the last ending at `end`
/// (where the ray met something, or its end); or a motor weapon's between his hands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beam {
    Blaster { from: Vector, along: Vector, quads: i32, end: Vector },
    Motor { from: Vector, to: Vector },
}

/// The Hyper Blaster's beam from `from` on `heading` and `tilt` (from straight down) for the attack's reach, cut where
/// a ray along it first meets something, Harry left out: a quad a 16th of the reach, as many as the metres to the hit
/// and one (16 where it meets nothing), the last ending at the hit or the ray's end.
fn blaster_beam(w: &mut World, attack: i32, from: Vector, heading: i16, tilt: i16) -> Beam {
    let reach = usize::try_from(attack).ok().and_then(|a| w.data.tables3d.attack_kinds.get(a)).map_or(0, |k| k.reach as i32);
    let mul = |a: i32, b: i32| a.wrapping_mul(b) >> 12;
    let (sin_tilt, cos_tilt) = (maths::sin(&w.data, tilt as i32), maths::cos(&w.data, tilt as i32));
    let (sin_heading, cos_heading) = (maths::sin(&w.data, heading as i32), maths::cos(&w.data, heading as i32));
    let along = [mul(mul(reach, sin_tilt), sin_heading), mul(reach, cos_tilt), mul(mul(reach, sin_tilt), cos_heading)];
    let harry = w.chars.list.len();
    let hit = crate::chars::with_space(w, |physics, space, _| physics.trace_from_character(space, from, along, Some(harry)));
    let quads = if hit.hit { (hit.distance >> 12) + 1 } else { 16 };
    Beam::Blaster { from, along, quads, end: hit.target }
}

/// `point` (in 256ths of a metre, in bone `bone`'s system) in the world, in 256ths of a metre, each part held to 16
/// bits as the game's point is.
fn place(w: &mut World, bone: usize, point: [i32; 3]) -> Vector {
    w.harry.bones.fit(RIGHT_FOOT + 1);
    w.harry.bones.world(bone).apply(point.map(|v| v as i16 as i32))
}

/// Harry's attack this frame (attack.rs:56-209; see the module).
pub fn update_attack(w: &mut World, s: &mut Services<'_>) {
    let attack = w.items.weapon.attack as i32;
    let (lower_state, st) = (w.harry.lower_state, w.harry.state);
    w.harry.aim.beam = None;
    let source = if lower_state < lower::AIM || FOOT_ATTACKS.contains(&attack) { RIGHT_FOOT } else { RIGHT_HAND };
    w.harry.bones.fit(RIGHT_FOOT + 1);
    let bone = w.harry.bones.world(source).translation;
    let position = bone.map(|v| v << 4);
    w.harry.aim.position = position;
    if w.harry.gas_timer != 0 {
        let count = &mut w.states.play_step_data[1];
        *count = count.wrapping_add(1);
        if w.harry.speed as i32 >= EXHAUST_EVERY_FRAME || *count % 2 != 0 {
            let weapon = w.save.equipped_weapon as i32 - crate::items::FIRST_WEAPON as i32;
            gunfire::shot(w, weapon, 0, 0, Shooter::Harry);
        }
    }
    let in_combat = !(state::UNK_7..LAST_HURT_STATE).contains(&st)
        && ((state::NONE..state::IDLE).contains(&st) || st == state::KICK_ENEMY || st == state::STOMP_ENEMY);
    if !in_combat {
        w.harry.aim.last_position = position;
        return;
    }
    let (mut heading, tilt);
    if attack >= FIRST_GUN && lower_state >= lower::AIM {
        let picked = place_of(w, w.harry.aim.picked);
        heading = match picked {
            Some(i) if st == state::COMBAT => {
                let c = &w.chars.list[i];
                maths::atan2(
                    c.position[0].wrapping_add(c.shape.box_x as i32).wrapping_sub(position[0]),
                    c.position[2].wrapping_add(c.shape.box_z as i32).wrapping_sub(position[2]),
                ) as i16
            }
            _ => {
                w.harry.angle_to_target = w.harry.rotation[1];
                w.harry.angle_to_target
            }
        };
        tilt = w.harry.aim.tilt;
        if w.combat.harry.phase > 0 {
            gunfire::shot(w, attack, tilt.clamp(FLASH_TILT_MIN, FLASH_TILT_MAX), heading, Shooter::Harry);
        }
    } else {
        let hand = if FOOT_ATTACKS.contains(&attack) || lower_state < lower::AIM {
            place(w, RIGHT_FOOT, [0, 60, 134])
        } else {
            // The weapon's point in his hand, by its reach.
            let reach = usize::try_from(attack).ok().and_then(|a| w.data.tables3d.attack_kinds.get(a)).map_or(0, |k| k.reach as i32);
            let q12 = |k: i32| reach * k >> 12;
            let point = match attack % attack::STEP {
                0 => [q12(15), -(reach * 75 >> 11), q12(75) >> 1],
                1 => [q12(15), -(q12(225) >> 1), reach * 45 >> 10],
                5 => [q12(15) >> 1, -(q12(135) >> 1), q12(495) >> 1],
                2 => [0, -q12(45), reach * 45 >> 10],
                7 => [0, -(q12(705) >> 1), q12(195)],
                4 => [q12(15) >> 1, -q12(105), q12(315) >> 1],
                6 => [q12(15) >> 1, -(q12(315) >> 1), q12(15)],
                _ => [0; 3],
            };
            place(w, RIGHT_HAND, point)
        };
        let dx = (position[0] >> 4).wrapping_sub(hand[0]);
        let dz = (position[2] >> 4).wrapping_sub(hand[2]);
        let distance = maths::sqrt(dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz)) as u32) as i32;
        heading = maths::atan2(hand[0].wrapping_sub(position[0] >> 4), hand[2].wrapping_sub(position[2] >> 4)) as i16;
        tilt = maths::atan2(distance, hand[1].wrapping_sub(position[1] >> 4)) as i16;
    }
    let h = &w.harry;
    let (upper_status, upper_keyframe) = (h.upper.anim.status as i32, h.upper.anim.keyframe);
    if attack == attack::HYPER_BLASTER && h.aiming != 0 && upper_status >= AIMING_STATUS && upper_keyframe >= 574 && st < state::IDLE {
        if st == state::NONE && w.harry.target.is_some() {
            w.harry.target = None;
        }
        let from = place(w, RIGHT_HAND, [0, -39, 87]).map(|v| v << 4);
        // With Auto Aiming his aim angle becomes the heading itself: the beam, the attack and its kept heading.
        if w.options.auto_aim {
            heading = w.harry.angle_to_target;
        }
        // (The first map's drawing of it is empty: no ray cast there.)
        if w.map.name != FIRST_MAP {
            w.harry.aim.beam = Some((w.clock.ticks, blaster_beam(w, attack, from, heading, tilt)));
        }
    }
    if st < state::IDLE {
        let lower_keyframe = w.harry.anim.keyframe;
        let motor = attack == attack::CHAINSAW && (572..584).contains(&upper_keyframe)
            || attack == attack::ROCK_DRILL && lower_keyframe >= 577 && upper_keyframe < 583;
        if motor {
            let from = place(w, RIGHT_HAND, [0; 3]).map(|v| v << 4);
            let to = place(w, LEFT_HAND, [0; 3]).map(|v| v << 4);
            if w.map.name != FIRST_MAP {
                w.harry.aim.beam = Some((w.clock.ticks, Beam::Motor { from, to }));
            }
        }
    }
    if w.harry.upper_state != upper::AIM_STOP {
        let phase = w.combat.harry.phase as i32;
        let aim = &w.harry.aim;
        let (from, along, up) = if attack >= FIRST_GUN {
            if aim.held_tilt != super::aim::NONE || aim.held_heading != aim.held_tilt {
                (aim.last_position, aim.held_heading, aim.held_tilt)
            } else {
                (aim.last_position, heading, tilt)
            }
        } else {
            (position, heading, tilt)
        };
        combat::start_harry_attack(w, s, phase, attack, from, along, up);
        let aim = &mut w.harry.aim;
        aim.attack_heading = heading as u16;
        aim.attack_tilt = tilt as u16;
    }
    w.harry.aim.last_position = position;
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::anim::bones::IDENTITY;
    use crate::chars::testing::{data, with_services, world};

    /// Harry with his right foot at (1, 2, 3) and his right hand at (4, 5, 6) (256ths of a metre), in gameplay.
    fn bones_world() -> World {
        let mut w = world(data());
        w.harry.bones.fit(20);
        w.harry.bones.list[RIGHT_FOOT].local = Transform { translation: [1, 2, 3], ..IDENTITY };
        w.harry.bones.list[RIGHT_HAND].local = Transform { translation: [4, 5, 6], ..IDENTITY };
        w.states.play_state = crate::PlayState::Gameplay;
        w
    }
    use crate::maths::Transform;

    /// With no weapon his attack comes from his right foot, as 4096ths of a metre; it is kept as last frame's.
    #[test]
    fn from_his_foot() {
        let mut w = bones_world();
        with_services(Path::new("/nonexistent"), |s| update_attack(&mut w, s));
        assert_eq!((w.harry.aim.position, w.harry.aim.last_position), ([16, 32, 48], [16, 32, 48]));
        assert_eq!(w.combat.harry.position, [16, 32, 48]);
    }

    /// A gun aimed fires from where his hand was last frame, along the aim held from its last shot.
    #[test]
    fn a_gun_fires_along_the_held_aim() {
        let mut w = bones_world();
        w.items.weapon.attack = 32;
        w.harry.lower_state = lower::AIM;
        (w.harry.aim.last_position, w.harry.aim.held_heading, w.harry.aim.held_tilt) = ([7, 8, 9], 100, 200);
        with_services(Path::new("/nonexistent"), |s| update_attack(&mut w, s));
        let a = &w.combat.harry;
        assert_eq!((a.position, a.heading, a.tilt, a.kind), ([7, 8, 9], 100, 200, 32));
        assert_eq!(w.harry.aim.last_position, [64, 80, 96], "his hand this frame, for the next");
    }

    /// With Auto Aiming the Hyper Blaster's aim heading becomes Harry's aim angle (attack.rs:170-172): the beam, the
    /// attack itself and the attack's kept heading all go along it, not along the line from his hand to the enemy.
    #[test]
    fn the_blaster_with_auto_aiming_fires_along_his_aim_angle() {
        let mut d = data();
        d.tables3d.attack_kinds = vec![Default::default(); attack::HYPER_BLASTER as usize + 1];
        d.tables3d.attack_kinds[attack::HYPER_BLASTER as usize].reach = 0xF000;
        let mut w = world(d);
        w.harry.bones = bones_world().harry.bones;
        w.states.play_state = crate::PlayState::Gameplay;
        w.map.name = "map2_s00".into();
        w.options.auto_aim = true;
        w.items.weapon.attack = attack::HYPER_BLASTER as i8;
        w.harry.lower_state = lower::AIM;
        w.harry.state = state::COMBAT;
        w.harry.aiming = 1;
        w.harry.upper.anim.status = AIMING_STATUS as u8;
        w.harry.upper.anim.keyframe = 574;
        w.chars.list.push(crate::chars::Character { id: 7, kind: 1, position: [40960, 0, 81920], ..Default::default() });
        w.harry.aim.picked = Some(7);
        w.harry.angle_to_target = 1000;
        w.harry.aim.tilt = 1024;
        (w.harry.aim.held_heading, w.harry.aim.held_tilt) = (super::super::aim::NONE, super::super::aim::NONE);
        with_services(Path::new("/nonexistent"), |s| update_attack(&mut w, s));
        let Some((_, Beam::Blaster { along, .. })) = w.harry.aim.beam else { panic!("no beam: {:?}", w.harry.aim.beam) };
        assert!(along[0] > 0 && along[2] > 0, "the beam on his aim angle: {along:?}");
        assert_eq!((w.combat.harry.heading, w.harry.aim.attack_heading), (1000, 1000));
    }

    /// The Hyper Blaster's beam level along z for its reach: with nothing in its way, 16 quads to the reach's end.
    #[test]
    fn the_blaster_beam_with_nothing_in_its_way() {
        let mut d = data();
        d.tables3d.attack_kinds = vec![Default::default(); attack::HYPER_BLASTER as usize + 1];
        d.tables3d.attack_kinds[attack::HYPER_BLASTER as usize].reach = 0xF000;
        let mut w = world(d);
        let from = [4096, -4096, 8192];
        let beam = blaster_beam(&mut w, attack::HYPER_BLASTER, from, 0, 1024);
        assert_eq!(beam, Beam::Blaster { from, along: [0, 0, 0xF000], quads: 16, end: [4096, -4096, 8192 + 0xF000] });
    }
}
