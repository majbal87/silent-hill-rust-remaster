// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Combat's tests, with values taken from the translation (actor/combat.rs) and the attack kinds as the player's
//! program holds them.

use super::*;
use engine::Services;
use crate::chars::testing::{data, world};
use crate::effects::blood::{Slot, palette_for};
use crate::records::tables3d::AttackKind;

/// The attack kinds as the player's program holds them for the claw (48) and the grab (49); the others empty.
fn attack_kinds() -> Vec<AttackKind> {
    let mut kinds = vec![AttackKind::default(); 70];
    kinds[48] = AttackKind {
        reach: 3686,
        near_reach: 2867,
        damage: 15,
        least_size: [819, 819, 0],
        shot_interval: 819,
        shots: 51,
        rays_per_shot: 3,
        hit_start: 12,
        hit_length: 3,
        hurt_kind: 1,
        hurt_sound: 2,
        sound_group: 2,
        ..AttackKind::default()
    };
    kinds[49] = AttackKind { reach: 2457, near_reach: 1228, hit_start: 11, hit_length: 5, hurt_kind: 5, hurt_sound: 5, ..AttackKind::default() };
    kinds
}

/// A world in play with the attack kinds, a character at place 0 whose attack is of kind `kind`, its reach aimed along
/// +z from the origin (a metre's track from its last step), Harry alive.
fn with_attack(kind: u8) -> World {
    with_kinds(kind, attack_kinds())
}

fn with_kinds(kind: u8, kinds: Vec<AttackKind>) -> World {
    let mut d = data();
    d.tables3d.attack_kinds = kinds;
    let mut w = world(d);
    w.chars.list = vec![Character { kind: 7, used: true, ..Character::default() }];
    let a = &mut w.chars.list[0].attack;
    a.kind = kind;
    a.reach_from = [[0, 0, 2867], [0; 3], [0, 0, 3686 - 4096]];
    a.reach[0] = [0, 0, 819];
    w.harry.health = 100 << 12;
    w.harry.attack_received = -1;
    w.harry.attacker = -1;
    w.effects.reset_to(32, 8);
    w
}

/// A claw hit's damage (kind 48, 15 a hit): 15 x (4.5 - a random fraction) / 4, then by the lasting blow's step share;
/// the attack and the attacker named on Harry; no push (the claw's is 0); his blood spilled at the point, 2 drops in
/// his colour (kind 1) on a holder following him.
#[test]
fn claw_hit_damage() {
    let mut w = with_attack(48);
    let mut r = w.random.clone();
    let roll = 18432 - r.next_fraction();
    let quarter = roll >> 2;
    let full = ((((15i64 << 12) * quarter as i64) >> 12) as i32 as i64 * 1024 >> 12) as i32;
    assert_eq!(apply_hit(&mut w, None, Who::Character(0), Who::Harry, [0, -2048, 3267], 1024), -1);
    assert_eq!((w.harry.damage, w.harry.hit_push), (full, [0; 3]));
    assert_eq!((w.harry.attack_received, w.harry.attacker, w.chars.list[0].attack.hits), (48, 0, -1));
    let drops: Vec<_> = w.effects.slots.list.iter().filter_map(|s| if let Slot::Drop(d) = s { Some(d) } else { None }).collect();
    assert_eq!(drops.len(), 2);
    assert!(drops.iter().all(|d| d.palette == palette_for(1, w.options.blood_colour)));
    assert_eq!(w.effects.blood.holders[0].who, Who::Harry);
}

/// A hit on Harry while dead spills no blood; the grab's kind (49) holds no damage and no push, so its hit spills none
/// either.
#[test]
fn no_blood_dead_or_from_the_grab() {
    let mut w = with_attack(48);
    w.harry.health = -1;
    apply_hit(&mut w, None, Who::Character(0), Who::Harry, [0; 3], 4096);
    assert!(w.effects.slots.list.iter().all(|s| !matches!(s, Slot::Drop(_))));
    let mut w = with_attack(49);
    apply_hit(&mut w, None, Who::Character(0), Who::Harry, [0; 3], 4096);
    assert_eq!((w.harry.damage, w.harry.attack_received), (0, 49));
    assert!(w.effects.slots.list.iter().all(|s| !matches!(s, Slot::Drop(_))));
}

/// A push (a kind with one) along the attack's track made unit length: the track from the last step's start to this
/// one's, a metre along +z, pushes Harry by the push along +z.
#[test]
fn push_along_the_track() {
    let mut kinds = attack_kinds();
    kinds[48].push = 2048;
    let mut w = with_kinds(48, kinds);
    apply_hit(&mut w, None, Who::Character(0), Who::Harry, [0; 3], 4096);
    assert_eq!(w.harry.hit_push, [0, 0, 2048]);
}

/// Its checked flag cleared each frame; an attack left unchecked ends, its state cleared; one checked keeps on.
#[test]
fn unchecked_attack_ends() {
    let mut w = with_attack(48);
    let c = &mut w.chars.list[0];
    (c.attack.phase, c.attack.hits, c.attack.checked_until, c.attack.shots_fired) = (3, -1, 4096, 2);
    c.flags = ATTACK_CHECKED;
    clear_attack_checked(c);
    assert_eq!(c.flags, 0);
    c.flags = ATTACK_CHECKED;
    check_attack_unless_checked(&mut w, 0);
    assert_eq!(w.chars.list[0].attack.phase, 3);
    clear_attack_checked(&mut w.chars.list[0]);
    check_attack_unless_checked(&mut w, 0);
    let a = w.chars.list[0].attack.clone();
    assert_eq!((a.phase, a.hits, a.checked_until, a.shots_fired), (NO_ATTACK, 0, 0, 0));
    assert_eq!(w.chars.list[0].flags, ATTACK_CHECKED);
}

/// No attack in a frame that takes no time or out of play.
#[test]
fn no_attack_without_time_or_play() {
    let mut w = with_attack(48);
    w.clock.delta_time = 0;
    assert_eq!(start_attack(&mut w, 0, 0, 1, 48, [0; 3], 0, 1024), -1);
    assert_eq!(w.chars.list[0].attack.phase, NO_ATTACK);
    w.clock.delta_time = 136;
    w.states.play_state = PlayState::ReadMessage;
    assert_eq!(start_attack(&mut w, 0, 0, 1, 48, [0; 3], 0, 1024), -1);
    assert_eq!(w.chars.list[0].attack.phase, NO_ATTACK);
}

/// The reach's box widened to the kind's least size on each axis (the claw: 819 across and 819 high, none along):
/// the claw's reach (819 along +z from its start) stretches half its size each way across and up and down. Harry
/// (942 round) beside the reach, his side 920 or 940 past it, is caught only by the widened box (409 more each way); a
/// kind with no least size misses him there. His feet 300 above the reach's start are caught the same way, and 500
/// above miss even widened.
#[test]
fn reach_widened_to_the_least_size() {
    let claw = |least_size: [u16; 3], beside: i32, up: i32| {
        let mut kinds = attack_kinds();
        kinds[48].least_size = least_size;
        let mut w = with_kinds(48, kinds.clone());
        w.harry.shape.state = crate::physics::STATE_NPC;
        w.harry.shape.outer_radius = 942;
        w.harry.shape.top = -6553;
        w.harry.position = [beside, -up, 2867 + 400];
        fire_along(&mut w, None, Who::Character(0), 0, &kinds[48], 4096)
    };
    for beside in [409 + 920, 409 + 940] {
        assert_eq!(claw([819, 819, 0], beside, 0), -1, "{beside} across: in the widened box");
        assert_eq!(claw([0; 3], beside, 0), 0, "{beside} across: no least size, no widening");
    }
    assert_eq!(claw([819, 819, 0], 409 + 950, 0), 0, "past the widened box");
    assert_eq!(claw([819, 819, 0], 0, 300), -1, "300 up: in the widened box");
    assert_eq!(claw([0; 3], 0, 300), 0, "300 up: no least size");
    assert_eq!(claw([819, 819, 0], 0, 500), 0, "500 up: past the widened box");
}

/// The claw (kind 48) along +z from the origin, its reach a metre: Harry (radius 942, top -6553, height 0) 4500 along
/// +z is hit at the point of his body toward three quarters along the reach, kept within his cylinder and his height in
/// two tries: level, by his radius; from below or above, by his height, then by his radius. The point is
/// where his first drop of blood falls, less its random scatter.
#[test]
fn reach_kept_within_harry() {
    for (foot_y, point) in [(0, [0, -1111, 3556]), (-400, [0, -1247, 3556]), (6900, [0, 1228, 3556])] {
        let mut w = with_attack(48);
        let a = &mut w.chars.list[0].attack;
        a.reach_from[0] = [0; 3];
        a.reach[0] = [0, 0, 4096];
        w.harry.position = [0, foot_y, 4500];
        let s = &mut w.harry.shape;
        (s.top, s.height, s.outer_radius, s.state) = (-6553, 0, 942, crate::physics::STATE_NPC);
        let kind = w.data.tables3d.attack_kinds[48].clone();
        let mut r = w.random.clone();
        r.next_fraction();
        let scatter: [i32; 3] = std::array::from_fn(|_| r.next_15_bits() % 512 - 255);
        assert_eq!(fire_along(&mut w, None, Who::Character(0), 0, &kind, 4096), -1, "foot {foot_y}");
        let drop = w.effects.slots.list.iter().find_map(|s| if let Slot::Drop(d) = s { Some(d) } else { None }).expect("a drop");
        let at = [drop.x - scatter[0], drop.y - scatter[1], drop.z - scatter[2]];
        assert_eq!(at, point, "foot {foot_y}");
    }
}

// ---- Harry's attacks on the characters, the guns, the weapons' sounds ---------------------------------------------

/// Made-up attack kinds for Harry's tests: a knife blow (0: 10 damage, reach 1.2 metres from 0.2, its window
/// keyframes 2-5, ends on a hit, sound group 3), a kick (8: push 4096), the handgun (32: one ray of 10 metres, no
/// interval, spread 100, no blood), the shotgun (34: 5 rays, push 2048), each hit pushing (push 1024 for the knife).
fn harry_kinds() -> Vec<AttackKind> {
    let mut kinds = attack_kinds();
    kinds[0] = AttackKind { reach: 4915, near_reach: 819, damage: 10, push: 1024, hit_start: 2, hit_length: 3, hurt_kind: 2, sound_group: 3, ..AttackKind::default() };
    kinds[8] = AttackKind { reach: 4096, near_reach: 0, damage: 5, push: 4096, hit_start: 0, hit_length: 4, hurt_kind: 0, ..AttackKind::default() };
    kinds[32] = AttackKind { reach: 40960, damage: 20, rays_per_shot: 1, spread: 100, push: 2048, hit_start: 1, hit_length: 2, hurt_kind: SHOTS, ..AttackKind::default() };
    kinds[34] = AttackKind { reach: 40960, damage: 6, rays_per_shot: 5, spread: 200, sectors: 0x15, push: 2048, hit_start: 1, hit_length: 2, hurt_kind: SHOTS, ..AttackKind::default() };
    kinds
}

/// A character of kind `kind` at `at`, alive and colliding (radius 400, top -6000).
fn target(id: i32, kind: i32, at: [i32; 3]) -> Character {
    let mut c = Character { id, kind, used: true, health: 100 << 12, position: at, ..Character::default() };
    (c.shape.state, c.shape.outer_radius, c.shape.top) = (crate::physics::STATE_NPC, 400, -6000);
    c
}

/// A world in play with Harry's kinds, Harry at the origin facing +z, alive, his attack of kind `kind` aimed along +z
/// from his chest; the sounds recorded.
fn harry_world(kind: u8, chars: Vec<Character>) -> World {
    let mut d = data();
    d.tables3d.attack_kinds = harry_kinds();
    d.tables3d.sector_angles = vec![4096, 4096, 2048, 1365, 1024, 819, 682, 585, 512, 455, 409, 372, 341, 315, 292, 273];
    let mut w = world(d);
    w.chars.list = chars;
    w.harry.health = 100 << 12;
    (w.harry.shape.state, w.harry.shape.top, w.harry.shape.outer_radius) = (crate::physics::STATE_NPC, -6553, 942);
    w.harry.attack_received = -1;
    w.combat.harry.kind = kind;
    w.combat.harry.position = [0, -4096, 0];
    w.effects.reset_to(32, 8);
    w.sound.requests.recording = true;
    w
}

/// The roll of the next hit: 4.5 less the next fraction, over 4.
fn next_roll(w: &World) -> i32 {
    (18432 - w.random.clone().next_fraction()) >> 2
}

fn services<R>(f: impl FnOnce(&mut Services<'_>) -> R) -> R {
    crate::chars::testing::with_services(std::path::Path::new("/nonexistent"), f)
}

/// The knife's blow on a character not reeling: 4 times its damage by the roll, pushed along the blow's track; the
/// blade's sound and the character named hit; again in the same attack: the damage again, no sound; reeling: no
/// fourfold.
#[test]
fn a_blow_on_a_character() {
    services(|s| {
        let mut w = harry_world(0, vec![target(7, kind::AIR_SCREAMER, [0, 0, 2048])]);
        let a = &mut w.combat.harry;
        (a.reach_from, a.reach) = ([[0, 0, 1024], [0; 3], [0, 0, 0]], [[0, 0, 4096], [0; 3], [0, 0, 0]]);
        let roll = next_roll(&w);
        let once = mul_unsigned(10 << 12, roll) as i32 * 4;
        assert_eq!(apply_hit(&mut w, Some(s), Who::Harry, Who::Character(0), [0, -2048, 1648], 4096), 1);
        let c = &w.chars.list[0];
        assert_eq!((c.damage, c.push, c.attack_received), (once, [0, 0, 1023], 0));
        assert_eq!((w.combat.harry.hits, w.combat.harry.struck.as_slice()), (1, &[7][..]));
        assert_eq!(w.sound.requests.played, [1297]);
        assert!(w.effects.slots.list.iter().any(|s| matches!(s, Slot::Drop(_))), "its blood");
        let roll = next_roll(&w);
        apply_hit(&mut w, Some(s), Who::Harry, Who::Character(0), [0, -2048, 1648], 4096);
        assert_eq!(w.chars.list[0].damage, once + mul_unsigned(10 << 12, roll) as i32 * 4);
        assert_eq!(w.sound.requests.played, [1297], "no sound the second time");
        w.chars.list[0].flags = REELING;
        w.chars.list[0].damage = 0;
        let roll = next_roll(&w);
        apply_hit(&mut w, Some(s), Who::Harry, Who::Character(0), [0; 3], 4096);
        assert_eq!(w.chars.list[0].damage, mul_unsigned(10 << 12, roll) as i32);
    });
}

/// A kick on a character lying on the floor: 1000 by the roll (no fourfold: it reels), pushed along the reach on
/// the ground.
#[test]
fn a_kick_on_the_fallen() {
    services(|s| {
        let mut c = target(1, kind::GROANER, [0, 0, 2048]);
        c.flags = FALLEN | REELING;
        let mut w = harry_world(8, vec![c]);
        w.combat.harry.reach[0] = [0, 4096, 2048];
        let roll = next_roll(&w);
        apply_hit(&mut w, Some(s), Who::Harry, Who::Character(0), [0; 3], 4096);
        let c = &w.chars.list[0];
        assert_eq!((c.damage, c.push), (mul_unsigned(1000 << 12, roll) as i32, [0, 0, 4096]));
        assert_eq!(w.sound.requests.played, [1316]);
    });
}

/// Harry's blow along +z tests every character in the list's order: those within reach are hit (their places'
/// bits), one dead, one too far and one behind the attack are not.
#[test]
fn harry_blow_tests_the_characters_in_order() {
    services(|s| {
        let mut dead = target(3, kind::GROANER, [0, 0, 2048]);
        dead.health = -1;
        let chars = vec![
            target(1, kind::GROANER, [300, 0, 2400]),
            dead,
            target(4, kind::GROANER, [0, 0, 4 * 4096]),
            target(5, kind::GROANER, [0, 0, -3000]),
            target(6, kind::GROANER, [-300, 0, 3000]),
        ];
        let mut w = harry_world(0, chars);
        let a = &mut w.combat.harry;
        (a.reach_from[0], a.reach[0]) = ([0, -4096, 819], [0, 0, 4096]);
        let kind = w.data.tables3d.attack_kinds[0].clone();
        assert_eq!(fire_along(&mut w, Some(s), Who::Harry, 0, &kind, 4096), 1 | 16);
        let damaged: Vec<bool> = w.chars.list.iter().map(|c| c.damage > 0).collect();
        assert_eq!(damaged, [true, false, false, false, true]);
        assert_eq!(w.combat.harry.struck, [1, 6]);
    });
}

/// The handgun with no target: one ray, aimed by Harry's steadiness (an aim of 2 seconds: a quarter of the spread),
/// the random draws in the game's order (the spread, the ray's distance off the aim and its turn, the hit's roll); the
/// character it meets is hit along the ray, the window over after its one shot, an unaimed shot counted.
#[test]
fn a_handgun_shot() {
    services(|s| {
        let mut w = harry_world(32, vec![target(9, kind::AIR_SCREAMER, [0, -4096, 5 * 4096])]);
        w.harry.upper.anim.status = 1;
        w.harry.upper.anim.time = 0;
        w.harry.anims.base = vec![crate::anim::AnimInfo { playback: crate::anim::Playback::Once, status: 1, link_status: 1, duration: crate::anim::Duration::Constant(0), start_keyframe: 0, end_keyframe: 9 }; 2];
        w.harry.aim.time = 0x2000;
        let mut r = w.random.clone();
        let spread = mul(mul(4096, -0x1800).wrapping_add(0x1C00), 100);
        let spread = mul(spread, r.next_fraction());
        let off_aim = mul(spread, r.next_fraction());
        r.next_fraction();
        r.next_fraction();
        let after = r.seed;
        start_harry_attack(&mut w, s, 1, 32, [0, -4096, 0], 0, 1024);
        assert_eq!(w.combat.harry.phase, STARTED, "started; its window not reached");
        w.harry.upper.anim.time = 1 << 12;
        start_harry_attack(&mut w, s, 1, 32, [0, -4096, 0], 0, 1024);
        assert_eq!(w.random.seed, after, "four draws");
        assert!(off_aim.abs() < 30);
        let a = &w.combat.harry;
        assert_eq!((a.phase, a.shots_fired, a.hits, a.struck.as_slice()), (OVER, 1, 1, &[9][..]));
        assert!(w.chars.list[0].damage > 0 && w.chars.list[0].push[2] > 2000, "pushed along the ray");
        assert_eq!(w.sound.requests.played, [1286]);
        let st = &w.save.stats;
        assert_eq!((st.shots, st.close_shots, st.aim_time), (1, 0, 0), "unaimed: no range, no aim counted");
    });
}

/// The statistics: an aimed handgun shot by its range and hit, its aim time (at most 0x8000, by 16); a dark shot; a
/// katana's blow strong; a kick not counted.
#[test]
fn harry_attacks_counted() {
    let mut w = World::default();
    w.harry.aim.time = 0x9000;
    shots::count_harry_attack(&mut w, 1, weapons::attack::HANDGUN, 1);
    shots::count_harry_attack(&mut w, 0, weapons::attack::HANDGUN, 2);
    w.environment.current.preset.flags = DARK;
    shots::count_harry_attack(&mut w, 1, weapons::attack::HUNTING_RIFLE, 0);
    w.environment.current.preset.flags = 0;
    shots::count_harry_attack(&mut w, 1, weapons::attack::KATANA, -1);
    shots::count_harry_attack(&mut w, 1, weapons::attack::KICK, -1);
    let st = &w.save.stats;
    assert_eq!((st.shots, st.middle_shots, st.middle_hits, st.far_shots, st.far_hits), (3, 1, 1, 1, 0));
    assert_eq!((st.dark_shots, st.dark_hits, st.aim_time), (1, 1, 3 * (0x8000 >> 4)));
    assert_eq!((st.blows, st.blow_hits, st.strong_attacks), (1, 1, 1));
}

/// The chainsaw's motor: started at full volume its level plays and its windows open from the first keyframe;
/// faded out by the frame's time to silence, the motor's power and Harry's attack cleared.
#[test]
fn the_motor_weapons_sounds() {
    services(|s| {
        let mut w = harry_world(5, Vec::new());
        weapons::step_motor_sounds(&mut w, Some(s), weapons::attack::CHAINSAW, 0);
        assert!(w.combat.motor.running());
        assert_eq!(w.sound.requests.played, [1301]);
        let kind = AttackKind { hit_start: 7, hit_length: 3, ..AttackKind::default() };
        assert_eq!((window_start(&w, 5, &kind), window_length(&w, 5, &kind)), (0, 18));
        w.harry.gas_timer = 100;
        w.combat.harry.phase = SWEEPING;
        w.clock.delta_time = 68 * 40;
        weapons::step_motor_sounds(&mut w, Some(s), weapons::attack::CHAINSAW, 2);
        assert_eq!((w.combat.motor.volume, w.combat.motor.flags, w.harry.gas_timer, w.combat.harry.phase), (0, 0, 0, 0));
        assert!(!w.combat.motor.running());
        assert_eq!((window_start(&w, 5, &kind), window_length(&w, 5, &kind)), (7, 3));
    });
}

/// Equipping the handgun: its info and its 10 keyframe entries held, its 20 anim entries given, no target; another
/// weapon than the last loaded; again the same: not changed; the Hyper Blaster's last two entries none; no weapon:
/// the empty info.
#[test]
fn equipping() {
    let mut d = data();
    let t = &mut d.tables3d;
    t.weapon_infos = (0..11).map(|i| crate::records::tables3d::WeaponInfo { attack_sound: i, ..Default::default() }).collect();
    t.weapon_keyframes = (0..76).map(|i| crate::records::tables3d::AttackKeyframes { first: i, last: i + 1, ..Default::default() }).collect();
    t.weapon_anims = (0..150).map(|i| crate::records::maps::CharacterAnim { status: i as u8, ..Default::default() }).collect();
    let mut w = world(d);
    w.harry.target = Some(3);
    let e = weapons::equip_weapon(&mut w, weapons::attack::HANDGUN).unwrap();
    assert_eq!((e.weapon, e.changed, w.harry.target), (weapons::Weapon::Handgun, true, None));
    assert_eq!(w.combat.held.info.attack_sound, 6);
    assert_eq!((w.combat.held.first_keyframe(0), w.combat.held.last_keyframe(9)), (39, 49));
    assert_eq!(e.anims[0].as_ref().map(|a| a.status), Some(78));
    assert!(!weapons::equip_weapon(&mut w, weapons::attack::HANDGUN).unwrap().changed);
    let e = weapons::equip_weapon(&mut w, weapons::attack::HYPER_BLASTER).unwrap();
    assert_eq!((e.anims[17].as_ref().map(|a| a.status), e.anims[18].clone(), e.anims[19].clone()), (Some(149), None, None));
    assert_eq!(weapons::equip_weapon(&mut w, weapons::attack::KATANA + 10), None, "a hold is not a weapon's tap");
    assert_eq!(weapons::equip_weapon(&mut w, weapons::attack::NONE), None);
    assert_eq!(w.combat.held.info.attack_sound, 0);
}

/// A dying character counted once as killed, by shooting or by fighting by its last hit; up to 4000; none with no hit,
/// none once dead.
#[test]
fn kills_counted() {
    let mut w = harry_world(32, vec![target(1, kind::GROANER, [0; 3])]);
    let c = &mut w.chars.list[0];
    (c.health, c.flags, c.attack_received) = (0, crate::chars::DAMAGED, 32);
    count_kill(&mut w, 0);
    w.chars.list[0].attack_received = 0;
    w.save.stats.fight_kills = 4000;
    count_kill(&mut w, 0);
    w.chars.list[0].attack_received = -1;
    count_kill(&mut w, 0);
    w.chars.list[0].flags |= crate::chars::DEAD;
    w.chars.list[0].attack_received = 32;
    count_kill(&mut w, 0);
    assert_eq!((w.save.stats.shot_kills, w.save.stats.fight_kills), (1, 4000));
}

/// Combat's named values: no weapon at first (-1), Harry's attack in a character's order, the motor's state.
#[test]
fn named_values() {
    let mut w = World::default();
    w.combat.harry.phase = OVER;
    w.combat.harry.struck = vec![4];
    let v = named(&w);
    let get = |n: &str| v.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone()).unwrap();
    use engine::named::Value::{Int, List};
    assert!(v.iter().all(|(k, _)| k != "combat.weapon_attack" && k != "combat.aim_time"), "kept once, elsewhere");
    assert_eq!(get("combat.held.loaded"), Int(-1));
    let List(attack) = get("combat.harry.attack") else { panic!() };
    assert_eq!((attack.len(), attack[0].clone()), (5 + 4 + 1 + 3 + 18, Int(-1)));
    assert_eq!(get("combat.harry.struck"), List(vec![Int(4)]));
}
