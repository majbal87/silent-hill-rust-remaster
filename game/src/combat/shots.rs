// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! A gun's shots (the translation's actor/combat.rs:343-470): the shots due in the stretch of the attack's window just
//! checked, each its rays fired from the attack's place along its aim moved off by up to the spread, within its sector
//! of the turn; a ray that meets a character hits it. Harry's handgun and rifle (one ray a shot, no interval) are aimed
//! by his steadiness instead: the longer he has aimed the smaller the spread, larger in the dark, smaller near his
//! target and none within 2 metres. And Harry's attack counted in the statistics as it ends (combat.rs:625-643, the
//! translation's screens/results.rs:44-86).
//!
//! The fixed numbers, and who decided them: 0.5 and 2 seconds of aim, 1.75 down to 0.25 of the spread, at most 170, the
//! dark's half way to 170, the close range (a third of the reach), 2 metres, half a square metre and 16 more, the
//! statistics' most (50,000) and the aim's (0x8000): the game's.

use engine::Services;

use super::kind::{FIRST_ENEMY, LAST_ENEMY};
use super::weapons::attack;
use super::{SHOT_SHAKE, Who, apply_hit, attack_of, attack_of_mut, dark, length_sq, mul, position_of, root};
use crate::World;
use crate::chars::{HOLDING_STILL, with_space};
use crate::maths;
use crate::records::tables3d::AttackKind;

/// The ranges a shot counts by: its target within 2 metres, within a third of the reach, farther, in the dark; no
/// target.
const CLOSE: i32 = 0;
const MIDDLE: i32 = 1;
const FAR: i32 = 2;
const IN_THE_DARK: i32 = 3;
const NO_TARGET: i32 = -1;

/// What a gun's shots are fired with: the attack kind, the attack's phase, the time reached and the window's end
/// (4096ths of a keyframe), the aim's heading and tilt.
pub(super) struct Shot<'a> {
    pub kind: &'a AttackKind,
    pub phase: i16,
    pub time: i32,
    pub window_end: i32,
    pub heading: i32,
    pub tilt: i32,
}

/// The shots of `who`'s gun due from `checked_to` on up to the time reached, an interval apart (its kind's count of
/// shots; one with no interval), its kind's rays each. Each ray goes the kind's reach from the attack's place along its
/// aim moved off by up to the spread: within a sector of the turn (the kind's sectors' low four bits: how many; the
/// high four: how many sectors on each ray goes, 0 for 16), at a random distance up to the spread. A ray that meets a
/// character hits it (its direction kept as the attack's `reach[1]`); Harry's shots shake the controller.
/// `checked_to` moves on to the last shot (to the time reached once the gun may fire no more); `over` is set when the
/// window or the shots are done. How far Harry's target was (`CLOSE`, `MIDDLE`, `FAR`, `IN_THE_DARK`), or `NO_TARGET`
/// with no enemy targeted or for any other gun (combat.rs:343-470).
pub(super) fn fire(w: &mut World, mut s: Option<&mut Services<'_>>, who: Who, shot: &Shot<'_>, checked_to: &mut i32, over: &mut bool) -> i32 {
    let data = w.data.clone();
    let kind = shot.kind;
    let a = attack_of(w, who);
    let mut shots_left = a.shots_left as i32;
    let mut fired = a.shots_fired as u32;
    let interval = kind.shot_interval as i32;
    let reach = kind.reach as i32;
    let max_shots = if interval != 0 { (kind.shots as u32).max(1) } else { 1 };
    let sectors = kind.sectors as i32;
    let mut spread = kind.spread as i32;
    let sector = data.tables3d.sector_angles.get((sectors & 0xF) as usize).copied().unwrap_or(0) as i32;
    let sector_step = ((((sectors >> 4) - 1) & 0xF) + 1).wrapping_mul(sector);
    let rays = kind.rays_per_shot as i32;
    let mut range = NO_TARGET;
    if interval == 0 && rays == 1 {
        let aim_time = if who == Who::Harry { w.harry.aim.time } else { 0x2000 };
        let steadiness = ((aim_time.clamp(0x800, 0x2000) - 0x800) << 12) / 0x1800;
        // 1.75 down to 0.25 of the spread, at most 170.
        let mut radius = mul(mul(steadiness, -0x1800).wrapping_add(0x1C00), spread);
        if radius < 170 {
            if dark(w) {
                radius = (radius + 170) / 2;
            }
        } else {
            radius = 170;
        }
        let close = reach / 3;
        let target = w.harry.target.and_then(|id| w.chars.list.iter().find(|c| c.id == id && c.kind != crate::chars::NONE));
        if let Some(npc) = target
            && (FIRST_ENEMY..=LAST_ENEMY).contains(&npc.kind)
        {
            let from = position_of(w, who);
            let [dx, dy, dz]: [i32; 3] = std::array::from_fn(|i| from[i].wrapping_sub(npc.position[i]));
            let distance_sq = length_sq(dx, dy, dz);
            let distance = root(distance_sq);
            // (the flag the game names "targeted" for this test)
            if npc.flags & HOLDING_STILL != 0 {
                // Sure within 0.5 square metres; up to 16 more, the radius scaled by them / 16.
                let excess = distance_sq.wrapping_sub(0x800);
                if excess < 0 {
                    radius = 0;
                } else if excess <= 0xFFFF {
                    radius = mul(radius, (excess << 12) >> 16);
                }
            }
            range = if dark(w) {
                IN_THE_DARK
            } else if close < distance {
                FAR
            } else if distance <= 0x2000 {
                radius = 0;
                CLOSE
            } else {
                radius -= radius / 2;
                MIDDLE
            };
        }
        spread = mul(radius, w.random.next_fraction());
    }
    let mut ray_angle = sector_step.wrapping_mul(shot.phase as i32 - 2) >> 12;
    let mut shot_at = checked_to.wrapping_add(interval);
    let from = attack_of(w, who).position;
    // The attacker's own body is not met by its rays (Harry's is the last of the bodies).
    let excluded = match who {
        Who::Harry => w.chars.list.len(),
        Who::Character(i) => i,
    };
    while shots_left != 0 && fired < max_shots && shot.time >= shot_at {
        for _ in 0..rays {
            let off_aim = mul(spread, w.random.next_fraction());
            let around = ray_angle.wrapping_add(mul(sector, w.random.next_fraction() - 0x800));
            let ray_heading = shot.heading.wrapping_add(off_aim.wrapping_mul(maths::sin(&data, around)) >> 12);
            let ray_tilt = shot.tilt.wrapping_add(off_aim.wrapping_mul(maths::cos(&data, around)) >> 12);
            let down = maths::cos(&data, ray_tilt);
            let across = maths::sin(&data, ray_tilt);
            let x = across.wrapping_mul(maths::sin(&data, ray_heading)) >> 12;
            let z = across.wrapping_mul(maths::cos(&data, ray_heading)) >> 12;
            let ray = [reach.wrapping_mul(x) >> 12, reach.wrapping_mul(down) >> 12, reach.wrapping_mul(z) >> 12];
            attack_of_mut(w, who).reach[0] = ray;
            ray_angle = ray_angle.wrapping_add(sector_step);
            if who == Who::Harry {
                crate::input::start_pattern(w, SHOT_SHAKE);
            }
            let hit = with_space(w, |physics, space, _| physics.trace_from_character(space, from, ray, Some(excluded)));
            let met = match hit.character {
                Some(body) if body == w.chars.list.len() => Some(Who::Harry),
                Some(body) => Some(Who::Character(body)),
                None => None,
            };
            if hit.hit
                && let Some(target) = met
            {
                attack_of_mut(w, who).reach[1] = [x, down, z];
                apply_hit(w, s.as_deref_mut(), who, target, hit.target, 0);
            }
        }
        shot_at = shot_at.wrapping_add(interval);
        fired += 1;
        shots_left -= 1;
    }
    if shot_at >= shot.window_end {
        *over = true;
    } else {
        shot_at = shot_at.wrapping_sub(interval);
    }
    if shots_left == 0 || fired >= max_shots {
        shot_at = shot.time;
        *over = true;
    }
    *checked_to = shot_at;
    let a = attack_of_mut(w, who);
    a.checked_until = shot_at;
    a.shots_fired = fired as u8;
    a.shots_left = shots_left as u8;
    range
}

/// The kinds of attack the statistics count: shots by range (`CLOSE` to `IN_THE_DARK`), a Hyper Blaster shot, a shot
/// with no target, a blow, a strong weapon's blow.
const HYPER_BLASTER_SHOT: i32 = 4;
const UNAIMED: i32 = 5;
const BLOW: i32 = 6;
const STRONG_BLOW: i32 = 7;

/// The most a statistic counts to, and the most of one shot's aim counted.
const MOST: u16 = 50000;
const MOST_AIM: i32 = 0x8000;
/// The aim time's bits in the save (the game's 28-bit count).
const AIM_BITS: u32 = (1 << 28) - 1;

/// Harry's attack of `attack` just over counted in the statistics (combat.rs:625-643): the handgun's and the rifle's
/// shots by how far the target was (`range`; in the dark, or with no target), the shotgun's, the Hyper Blaster's, the
/// motor weapons' and the katana's blows (strong), any other blow but the kick and the stomp; whether it hit (`hits`)
/// and, for an aimed shot, how long he aimed (results.rs:44-86).
pub(super) fn count_harry_attack(w: &mut World, hits: i32, attack: i32, range: i32) {
    let kind = match attack {
        attack::HANDGUN | attack::HUNTING_RIFLE if range == NO_TARGET => UNAIMED,
        attack::HANDGUN | attack::HUNTING_RIFLE if dark(w) => IN_THE_DARK,
        attack::HANDGUN | attack::HUNTING_RIFLE => range,
        attack::SHOTGUN => UNAIMED,
        attack::HYPER_BLASTER => HYPER_BLASTER_SHOT,
        attack::ROCK_DRILL
        | attack::CHAINSAW
        | attack::KATANA
        | attack::ROCK_DRILL_HOLD
        | attack::CHAINSAW_HOLD
        | 16
        | attack::ROCK_DRILL_MULTI_TAP
        | attack::CHAINSAW_MULTI_TAP
        | 26 => STRONG_BLOW,
        attack::KICK | attack::STOMP => return,
        _ => BLOW,
    };
    let aim_time = w.harry.aim.time;
    let stats = &mut w.save.stats;
    let count_one = |n: &mut u16| {
        if *n < MOST {
            *n = n.wrapping_add(1);
            return true;
        }
        false
    };
    match kind {
        CLOSE | MIDDLE | FAR | IN_THE_DARK | HYPER_BLASTER_SHOT | UNAIMED => {
            if kind == HYPER_BLASTER_SHOT {
                count_one(&mut stats.strong_attacks);
            }
            if !count_one(&mut stats.shots) {
                return;
            }
            if kind != UNAIMED {
                stats.aim_time = stats.aim_time.wrapping_add((aim_time.min(MOST_AIM) >> 4) as u32) & AIM_BITS;
            }
            let (shots, hit) = match kind {
                CLOSE => (&mut stats.close_shots, None),
                MIDDLE => (&mut stats.middle_shots, Some(&mut stats.middle_hits)),
                FAR => (&mut stats.far_shots, Some(&mut stats.far_hits)),
                IN_THE_DARK => (&mut stats.dark_shots, Some(&mut stats.dark_hits)),
                _ => return,
            };
            count_one(shots);
            if let Some(hit) = hit
                && hits != 0
            {
                count_one(hit);
            }
        }
        _ => {
            if kind == STRONG_BLOW {
                count_one(&mut stats.strong_attacks);
            }
            count_one(&mut stats.blows);
            if hits != 0 {
                count_one(&mut stats.blow_hits);
            }
        }
    }
}
