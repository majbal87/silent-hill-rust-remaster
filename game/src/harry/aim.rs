// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Harry's aim (translation actor/player/mod.rs's player state, physics/movement.rs:133-260, status.rs:58-99; Version
//! 2's copies): what he aims at and how, the attack's window and input, and the three ways the game picks a target:
//! the best character in reach of his facing (`pick_target`), a nearer one in the line of his shot (`closer_target`),
//! and an enemy on the floor in reach of a kick or a stomp (`enemy_in_kick_reach`).
//!
//! The game keeps the character he aims at (`w.harry.target`) apart from the one its last pick found (`picked`): a
//! pick may find a new one while he is still locked on the old.
//!
//! The fixed numbers, and who decided them: the pick's modes, reaches and radii (its callers'), the floor flag that
//! sends a character to the back of the pick, the kick's reaches (1.2 metres for the flying enemies, 0.65 for the
//! Creeper, 0.85 for the others), its 0.3 metre of height and its -90 to 112 degrees: the game's. Removed: the
//! original looked only at its six character slots (the console's memory); here every character in the list, in its
//! order.

use crate::World;
use crate::maths::{self, Vector};

/// No aim held from a shot.
pub const NONE: i16 = -1;

/// Level: the tilt he aims at with no target (a quarter turn from straight down).
pub const LEVEL: i16 = 1024;

/// Harry's aim and his attack's window, as his upper body's weapon states keep them: the character the last pick
/// found (by its id in `w.chars`; none: none), the tilt he aims at (from straight down; level 1024), the frames his
/// aim has held still on its target, the turn his upper body eases toward while he switches targets, how long he has
/// aimed (4.12 seconds; a shot's spread narrows with it), where his target was when he last looked, a gun's aim held
/// from its last shot (heading and tilt; `NONE` none), his attack's heading and tilt this frame, where his attack
/// comes from (his right foot or hand) this frame and last frame, the keyframes of his attack's hit window, the input
/// that started it (0 a tap, 1 a hold, 2 a second tap), a second tap asked, his attack's animation, the way the
/// stick asks the rock drill to go (1 up, -1 down, 0 neither), the weapon attack a map keeps while his hand is empty,
/// the height his weapon's attack comes from (4096ths of a metre from his feet, y down), and the beam his weapon
/// shows, with the step that made it (none: none).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aim {
    pub picked: Option<i32>,
    pub tilt: i16,
    pub still_frames: i32,
    pub flex_toward: i32,
    pub time: i32,
    pub target_position: Vector,
    pub held_heading: i16,
    pub held_tilt: i16,
    pub attack_heading: u16,
    pub attack_tilt: u16,
    pub position: Vector,
    pub last_position: Vector,
    pub window_start: i32,
    pub window_end: i32,
    pub input_kind: i32,
    pub multi_tap: bool,
    pub animation: i32,
    pub way: i32,
    pub kept_weapon_attack: i8,
    pub attack_height: i16,
    pub beam: Option<(u32, super::attack::Beam)>,
}

impl Default for Aim {
    /// Nothing aimed at, no aim held from a shot (the original began with a held aim of 0 and 0, straight down: its
    /// first unaimed shot after power-on went into the floor, a bug fixed here), no weapon kept.
    fn default() -> Aim {
        Aim {
            picked: None,
            tilt: 0,
            still_frames: 0,
            flex_toward: 0,
            time: 0,
            target_position: [0; 3],
            held_heading: NONE,
            held_tilt: NONE,
            attack_heading: 0,
            attack_tilt: 0,
            position: [0; 3],
            last_position: [0; 3],
            window_start: 0,
            window_end: 0,
            input_kind: 0,
            multi_tap: false,
            animation: 0,
            way: 0,
            kept_weapon_attack: -1,
            attack_height: 0,
            beam: None,
        }
    }
}

/// A character's flag that sends it to the back of a pick (lying on the floor), and the enemy on the floor a kick or a
/// stomp may reach (the same bit).
const ON_FLOOR: i16 = 2;

/// Half a turn: the highest a target may be above him (straight up).
const HALF_TURN: i16 = 2048;

/// Character kinds hit by a kick from farther away (the Air Screamer, the Night Flutter) and from nearer (the
/// Creeper).
const AIR_SCREAMER: i32 = 2;
const NIGHT_FLUTTER: i32 = 3;
const CREEPER: i32 = 11;

/// `x` squared through 6 bits less, to keep the squares in 32 bits.
fn square_q6(x: i32) -> i32 {
    (x >> 6).wrapping_mul(x >> 6)
}

/// The length of (`x`, `z`), through 6 bits less.
fn length_xz(x: i32, z: i32) -> i32 {
    (maths::sqrt(square_q6(x).wrapping_add(square_q6(z)) as u32) as i32) << 6
}

/// The middle of character `i`'s collision box: its place moved by its box's offset, at its eyes' height.
fn box_middle(w: &World, i: usize) -> Vector {
    let c = &w.chars.list[i];
    [
        c.position[0].wrapping_add(c.shape.box_x as i32),
        c.position[1].wrapping_add(c.shape.eyes as i32),
        c.position[2].wrapping_add(c.shape.box_z as i32),
    ]
}

/// The place in the list of the character with id `id`.
pub(super) fn place_of(w: &World, id: Option<i32>) -> Option<usize> {
    let id = id?;
    w.chars.list.iter().position(|c| c.id == id)
}

/// A ray from `from` along `offset` meets character `i` first (Harry's own body left out).
fn ray_reaches(w: &mut World, from: Vector, offset: Vector, i: usize) -> bool {
    let harry = w.chars.list.len();
    let hit = crate::chars::with_space(w, |physics, space, _| physics.trace_from_character(space, from, offset, Some(harry)));
    hit.hit && hit.character == Some(i)
}

/// The character Harry's aim picks from `from` (physics/movement.rs:139-260): its id, the tilt to it written to his
/// aim's tilt; none when none is found. The characters counted are alive, with a tilt from straight down to straight
/// up, and:
/// - modes 0-2: within `radius` of `from` and `reach` (an angle) of his facing; mode 1 only those on one side of his
///   target (to his right of where he aims), mode 2 the other, neither his target itself;
/// - modes 3-5: within `radius` (on the ground plane) of the point `reach` (a distance) ahead of `from` along his
///   facing.
///
/// In modes 0, 3, 4 and 5 his target, if counted, is kept at once. Otherwise the best is tried first: those on the
/// floor last, then by mode (0 and 3: the nearest his facing; 1: the most to the left; 2: the most to the right; 4:
/// the distance squared by the angle; 5: the nearest), and the first a ray from `from` reaches is picked.
pub fn pick_target(w: &mut World, from: Vector, reach: i16, radius: i32, mode: i32) -> Option<i32> {
    let data = std::sync::Arc::clone(&w.data);
    let [x, y, z] = from;
    let (facing, toward) = (w.harry.rotation[1] as i32, w.harry.angle_to_target as i32);
    let target = place_of(w, w.harry.target);
    let (mut places, mut pitches, mut angles, mut distances) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for i in 0..w.chars.list.len() {
        let c = &w.chars.list[i];
        if c.kind == crate::chars::NONE || c.health < 0 {
            continue;
        }
        let [box_x, box_y, box_z] = box_middle(w, i);
        let mut angle;
        let mut distance = 0;
        if mode < 3 {
            let to_box = square_q6(x.wrapping_sub(box_x)).wrapping_add(square_q6(y.wrapping_sub(box_y))).wrapping_add(square_q6(z.wrapping_sub(box_z)));
            if square_q6(radius) < to_box {
                continue;
            }
            angle = maths::atan2(box_x.wrapping_sub(x), box_z.wrapping_sub(z)) as i16;
            let off_facing = maths::wrap_signed(facing - angle as i32);
            if (reach as i32) < off_facing.abs() {
                continue;
            }
            if mode != 0 {
                if target == Some(i) {
                    continue;
                }
                angle = maths::wrap_signed(angle as i32 - toward) as i16;
                if mode == 1 && angle < 0 || mode == 2 && angle > 0 {
                    continue;
                }
            }
        } else {
            let ahead_x = x.wrapping_add((reach as i32).wrapping_mul(maths::sin(&data, facing)) >> 12);
            let ahead_z = z.wrapping_add((reach as i32).wrapping_mul(maths::cos(&data, facing)) >> 12);
            let to_box = square_q6(ahead_x.wrapping_sub(box_x)).wrapping_add(square_q6(ahead_z.wrapping_sub(box_z)));
            if square_q6(radius) < to_box {
                continue;
            }
            let heading = maths::atan2(box_x.wrapping_sub(x), box_z.wrapping_sub(z));
            angle = maths::wrap_signed(heading.wrapping_sub(facing)) as i16;
            if mode != 3 {
                distance = length_xz(box_x.wrapping_sub(x), box_z.wrapping_sub(z));
            }
        }
        let pitch = maths::atan2(length_xz(box_x.wrapping_sub(x), box_z.wrapping_sub(z)), box_y.wrapping_sub(y)) as i16;
        if !(0..=HALF_TURN).contains(&pitch) {
            continue;
        }
        if (mode < 1 || mode >= 3) && target == Some(i) {
            w.harry.aim.tilt = pitch;
            return Some(w.chars.list[i].id);
        }
        places.push(i);
        pitches.push(pitch);
        angles.push(angle);
        distances.push(distance);
    }
    let count = places.len();
    let last = |w: &World, i: usize| w.chars.list[i].flags & ON_FLOOR != 0;
    let mut i = 0;
    while i < count {
        // The best of the rest brought to `i`.
        for j in i + 1..count {
            if last(w, places[i]) == last(w, places[j]) {
                let worse = match mode {
                    0 | 3 => (angles[i] as i32).abs() > (angles[j] as i32).abs(),
                    1 => angles[i] > angles[j],
                    2 => angles[i] < angles[j],
                    4 => square_q6(distances[i]).wrapping_mul((angles[i] as i32).abs()) > square_q6(distances[j]).wrapping_mul((angles[j] as i32).abs()),
                    5 => distances[i] > distances[j],
                    _ => false,
                };
                if !worse {
                    continue;
                }
            } else if !last(w, places[i]) {
                continue;
            }
            if mode > 3 && mode < 6 {
                distances.swap(i, j);
            }
            angles.swap(i, j);
            pitches.swap(i, j);
            places.swap(i, j);
        }
        // Picked if a ray reaches it.
        let middle = box_middle(w, places[i]);
        let offset = [0, 1, 2].map(|k| middle[k].wrapping_sub(from[k]));
        if ray_reaches(w, from, offset, places[i]) {
            break;
        }
        i += 1;
    }
    if i < count {
        w.harry.aim.tilt = pitches[i];
        return Some(w.chars.list[places[i]].id);
    }
    None
}

/// The character Harry's shot from `from` goes to, given `enemy` (by its id) found ahead (physics/movement.rs:262-314):
/// another alive within `max_turn` of its heading and tilt from `from`, nearer on the ground plane and reached by a
/// ray, else it; its id, the tilt and the heading to it. None when no enemy was found.
pub fn closer_target(w: &mut World, from: Vector, enemy: Option<i32>, max_turn: i32) -> Option<(i32, i16, i16)> {
    let npc = place_of(w, enemy)?;
    let offset_to = |w: &World, i: usize| {
        let middle = box_middle(w, i);
        [0, 1, 2].map(|k| middle[k].wrapping_sub(from[k]))
    };
    let offset = offset_to(w, npc);
    let mut best_distance = length_xz(offset[0], offset[2]);
    let first_heading = maths::atan2(offset[0], offset[2]) as i16;
    let first_pitch = maths::atan2(best_distance, offset[1]) as i16;
    let (mut target, mut pitch, mut heading) = (npc, first_pitch, first_heading);
    let turn_from = |first: i16, angle: i16| maths::wrap_signed(first as i32 - angle as i32).abs();
    for i in 0..w.chars.list.len() {
        let other = &w.chars.list[i];
        if other.kind == crate::chars::NONE || other.health < 0 || i == npc {
            continue;
        }
        let offset = offset_to(w, i);
        let other_heading = maths::atan2(offset[0], offset[2]) as i16;
        if max_turn < turn_from(first_heading, other_heading) {
            continue;
        }
        let distance = length_xz(offset[0], offset[2]);
        if best_distance < distance {
            continue;
        }
        let other_pitch = maths::atan2(distance, offset[1]) as i16;
        if max_turn < turn_from(first_pitch, other_pitch) {
            continue;
        }
        if ray_reaches(w, from, offset, i) {
            target = i;
            pitch = other_pitch;
            best_distance = distance;
            heading = other_heading;
        }
    }
    Some((w.chars.list[target].id, pitch, heading))
}

/// Whether an enemy on the floor is in reach of a kick or a stomp (status.rs:58-99), not while Harry changes between a
/// walk and a run nor while he aims a gun: the first character alive on the floor within its reach on the ground
/// plane, within 0.3 metre of his height, whose direction is between -90 and 112 degrees from where he faces, becomes
/// his target; none, he has none.
pub fn enemy_in_kick_reach(w: &mut World) -> bool {
    if w.harry.walk_run_change {
        return false;
    }
    let here = w.harry.position;
    if w.harry.aiming == 0 || (w.items.weapon.attack as i32) < super::FIRST_GUN {
        for i in 0..w.chars.list.len() {
            let c = &w.chars.list[i];
            let kind = c.kind;
            if kind == crate::chars::NONE {
                continue;
            }
            let reach = match kind {
                AIR_SCREAMER | NIGHT_FLUTTER => 4915,
                CREEPER => 2662,
                _ => 3481,
            };
            let there = [c.position[0].wrapping_add(c.shape.box_x as i32), c.position[1], c.position[2].wrapping_add(c.shape.box_z as i32)];
            if !maths::farther_xz(here, there, reach)
                && there[1].wrapping_sub(here[1]).wrapping_abs() < 1228
                && c.health > 0
                && c.flags & ON_FLOOR != 0
            {
                let toward = maths::atan2(there[0].wrapping_sub(here[0]), there[2].wrapping_sub(here[2]));
                let turn = maths::shortest_turn(w.harry.rotation[1] as i32, ((toward + 4096) & 4095) as i16 as i32);
                if ((turn as u16 as i32 + 1023) as u16) < 2303 {
                    w.harry.target = Some(c.id);
                    return true;
                }
            }
        }
    }
    w.harry.target = None;
    false
}

/// The heading from Harry to character `i`'s box.
pub(super) fn heading_to(w: &World, i: usize) -> i32 {
    let c = &w.chars.list[i];
    let h = w.harry.position;
    maths::atan2(
        c.position[0].wrapping_add(c.shape.box_x as i32).wrapping_sub(h[0]),
        c.position[2].wrapping_add(c.shape.box_z as i32).wrapping_sub(h[2]),
    )
}

/// Harry's weapon values for the named line: `harry.upper_state`, `harry.lower_state`, `harry.aiming`, `harry.target`
/// (its id; -1 none) and `harry.aim` (the character picked (-1 none), the tilt, the aim time, the frames held still,
/// the held heading and tilt, the attack's heading and tilt, the window's start and end, the input, the way, the
/// weapon's keyframe entry).
pub fn named(w: &World, put: &mut dyn FnMut(&str, engine::named::Value)) {
    use engine::named::Value;
    let h = &w.harry;
    let a = &h.aim;
    put("harry.upper_state", Value::Int(h.upper_state as i64));
    put("harry.lower_state", Value::Int(h.lower_state as i64));
    put("harry.aiming", Value::Int(h.aiming as i64));
    put("harry.target", Value::Int(h.target.unwrap_or(-1) as i64));
    let values = [
        a.picked.unwrap_or(-1) as i64,
        a.tilt as i64,
        a.time as i64,
        a.still_frames as i64,
        a.held_heading as i64,
        a.held_tilt as i64,
        a.attack_heading as i64,
        a.attack_tilt as i64,
        a.window_start as i64,
        a.window_end as i64,
        a.input_kind as i64,
        a.way as i64,
        h.special as i64,
    ];
    put("harry.aim", Value::List(values.iter().map(|&v| Value::Int(v)).collect()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chars::testing::{data, world};

    /// The named values: no target (-1), no aim held.
    #[test]
    fn named_values() {
        let w = world(data());
        let mut got = Vec::new();
        named(&w, &mut |k, v| got.push((k.to_string(), v)));
        use engine::named::Value::{Int, List};
        assert_eq!(got[3], ("harry.target".to_string(), Int(-1)));
        let List(aim) = &got[4].1 else { panic!() };
        assert_eq!((aim.len(), aim[0].clone(), aim[4].clone()), (13, Int(-1), Int(-1)));
    }

    fn enemy(w: &mut World, id: i32, position: Vector) {
        let mut c = crate::chars::Character { id, kind: 4, health: 100 << 12, position, ..Default::default() };
        c.shape.eyes = 0;
        w.chars.list.push(c);
    }

    /// An enemy on the floor 0.5 metre in front: in kick reach, and his target; behind him, not; standing, not.
    #[test]
    fn kick_reach() {
        let mut w = world(data());
        w.items.weapon.attack = -1;
        enemy(&mut w, 7, [0, 0, 2048]);
        w.chars.list[0].flags = ON_FLOOR;
        assert!(enemy_in_kick_reach(&mut w));
        assert_eq!(w.harry.target, Some(7));
        w.chars.list[0].position = [0, 0, -2048];
        assert!(!enemy_in_kick_reach(&mut w));
        assert_eq!(w.harry.target, None);
        w.chars.list[0].position = [0, 0, 2048];
        w.chars.list[0].flags = 0;
        assert!(!enemy_in_kick_reach(&mut w));
        // Aiming a gun: none.
        w.chars.list[0].flags = ON_FLOOR;
        (w.harry.aiming, w.items.weapon.attack) = (1, 32);
        assert!(!enemy_in_kick_reach(&mut w));
    }

    /// The pick in mode 0 with no map: a ray meets nothing, so nothing is picked; his target counted is kept at once
    /// (its tilt written).
    #[test]
    fn pick_keeps_the_target() {
        let mut w = world(data());
        enemy(&mut w, 5, [0, -4096, 4 * 4096]);
        assert_eq!(pick_target(&mut w, [0, -4096, 0], 568, 40960, 0), None, "no ray reaches it with no map");
        w.harry.target = Some(5);
        w.harry.aim.tilt = 0;
        assert_eq!(pick_target(&mut w, [0, -4096, 0], 568, 40960, 0), Some(5));
        assert_eq!(w.harry.aim.tilt, 1024, "level");
        // Out of the radius: not counted.
        assert_eq!(pick_target(&mut w, [0, -4096, 0], 568, 4096, 0), None);
        // Mode 1 never keeps the target.
        assert_eq!(pick_target(&mut w, [0, -4096, 0], 568, 40960, 1), None);
    }

    #[test]
    fn closer_target_needs_an_enemy() {
        let mut w = world(data());
        assert_eq!(closer_target(&mut w, [0; 3], None, 227), None);
        enemy(&mut w, 3, [0, 0, 4096]);
        let (id, pitch, heading) = closer_target(&mut w, [0; 3], Some(3), 227).unwrap();
        assert_eq!((id, pitch, heading), (3, 1024, 0));
    }
}
