// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The weapons: each weapon Harry can hold by the game's number for it, the weapon attacks (a weapon's number plus
//! 10 for a hold, 20 for a multi-tap; the kick and the stomp), what each weapon takes from the weapons' tables when he
//! equips it (its info, its 20 anim entries and 10 keyframe entries, the height its attack comes from, its animation
//! file), and the weapon's info and keyframe entries he holds.
//!
//! The weapons' tables are the game's data, converted from the disc (`records::tables3d`: `weapon_infos`,
//! `weapon_anims`, `weapon_keyframes`); which entries each weapon takes and the rest of `EQUIP` are the game's code
//! (the translation's actor/combat.rs:1396-1450, `equip_weapon`).
//!
//! The fixed numbers, and who decided them: the weapons' numbers and the attacks' steps (10, 20), each weapon's info,
//! first anim entry, first keyframe entry, attack height and animation file, 20 anim entries and 10 keyframe entries a
//! weapon: the game's. The Hyper Blaster's last two anim entries lie past the weapons' anim table (the original read
//! the keyframe entries' bytes after it as two anim entries): a bug of the original, fixed here by giving those two
//! statuses no entry (docs/notes/differences-from-the-original.md).

use engine::Services;

use crate::World;
use crate::records::maps::CharacterAnim;
pub use crate::records::tables3d::{AttackKeyframes, WeaponInfo};

/// A weapon Harry can hold, by the game's number for it (an item's number less 128).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weapon {
    KitchenKnife,
    SteelPipe,
    RockDrill,
    Hammer,
    Chainsaw,
    Katana,
    Axe,
    Handgun,
    HuntingRifle,
    Shotgun,
    HyperBlaster,
}

impl Weapon {
    /// Every weapon.
    pub const ALL: [Weapon; 11] = [
        Weapon::KitchenKnife,
        Weapon::SteelPipe,
        Weapon::RockDrill,
        Weapon::Hammer,
        Weapon::Chainsaw,
        Weapon::Katana,
        Weapon::Axe,
        Weapon::Handgun,
        Weapon::HuntingRifle,
        Weapon::Shotgun,
        Weapon::HyperBlaster,
    ];

    /// The game's number for it (its tap attack's).
    pub const fn id(self) -> i32 {
        match self {
            Weapon::KitchenKnife => 0,
            Weapon::SteelPipe => 1,
            Weapon::RockDrill => 2,
            Weapon::Hammer => 4,
            Weapon::Chainsaw => 5,
            Weapon::Katana => 6,
            Weapon::Axe => 7,
            Weapon::Handgun => 32,
            Weapon::HuntingRifle => 33,
            Weapon::Shotgun => 34,
            Weapon::HyperBlaster => 35,
        }
    }

    /// The weapon of number `id` (a tap attack's number), if any.
    pub fn from_id(id: i32) -> Option<Weapon> {
        Weapon::ALL.into_iter().find(|w| w.id() == id)
    }

    /// The weapon whose attack `attack` is (a tap, a hold or a multi-tap), if any.
    pub fn of_attack(attack: i32) -> Option<Weapon> {
        match attack {
            0..attack::FIRST_GUN => Weapon::from_id(attack % attack::STEP),
            _ => Weapon::from_id(attack).filter(|w| w.is_gun()),
        }
    }

    /// A gun (the handgun, the hunting rifle, the shotgun, the Hyper Blaster).
    pub const fn is_gun(self) -> bool {
        matches!(self, Weapon::Handgun | Weapon::HuntingRifle | Weapon::Shotgun | Weapon::HyperBlaster)
    }

    /// A motor weapon (the chainsaw, the rock drill).
    pub const fn is_motor(self) -> bool {
        matches!(self, Weapon::Chainsaw | Weapon::RockDrill)
    }
}

/// The weapon attacks (the attack kinds' numbers Harry's attacks use): a weapon's number, plus `HOLD` for the attack
/// held, plus `MULTI_TAP` for the attack tapped again; the kick and the stomp; no weapon.
pub mod attack {
    pub const KITCHEN_KNIFE: i32 = 0;
    pub const STEEL_PIPE: i32 = 1;
    pub const ROCK_DRILL: i32 = 2;
    pub const HAMMER: i32 = 4;
    pub const CHAINSAW: i32 = 5;
    pub const KATANA: i32 = 6;
    pub const AXE: i32 = 7;
    pub const KICK: i32 = 8;
    pub const STOMP: i32 = 9;
    /// The first gun's number: the attacks below are the melee weapons' taps, holds and multi-taps.
    pub const FIRST_GUN: i32 = 30;
    pub const HANDGUN: i32 = 32;
    pub const HUNTING_RIFLE: i32 = 33;
    pub const SHOTGUN: i32 = 34;
    pub const HYPER_BLASTER: i32 = 35;
    /// The step from a tap to a hold, and from a tap to a multi-tap.
    pub const STEP: i32 = 10;
    pub const HOLD: i32 = 10;
    pub const MULTI_TAP: i32 = 20;
    pub const ROCK_DRILL_HOLD: i32 = ROCK_DRILL + HOLD;
    pub const CHAINSAW_HOLD: i32 = CHAINSAW + HOLD;
    pub const ROCK_DRILL_MULTI_TAP: i32 = ROCK_DRILL + MULTI_TAP;
    pub const CHAINSAW_MULTI_TAP: i32 = CHAINSAW + MULTI_TAP;
    /// No weapon.
    pub const NONE: i32 = -1;
}

/// Harry's statuses for the held weapon's animations (56-75): 20 a weapon. A weapon's 10 keyframe entries.
pub const WEAPON_ANIMS: usize = 20;
pub const FIRST_WEAPON_STATUS: usize = 56;
pub const WEAPON_KEYFRAMES: usize = 10;

/// What a weapon takes from the weapons' tables when Harry equips it: its info (a place in `weapon_infos`), its first
/// anim entry and first keyframe entry, the height his attack comes from (4096ths of a metre from his feet, y down),
/// and its animation file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Equip {
    pub info: usize,
    pub first_anim: usize,
    pub first_keyframes: usize,
    pub attack_height: i16,
    pub animation_file: i32,
}

/// What `weapon` takes (combat.rs:1418-1432, :1440-1450).
pub const fn equip(weapon: Weapon) -> Equip {
    let (info, first_anim, first_keyframes, attack_height, animation_file) = match weapon {
        Weapon::KitchenKnife => (1, 30, 15, -0x1030, 107),
        Weapon::Axe => (3, 0, 0, -0xFD0, 105),
        Weapon::Hammer => (2, 10, 5, -0xEC0, 106),
        Weapon::SteelPipe => (2, 20, 10, -0xEC0, 106),
        Weapon::Chainsaw => (4, 50, 25, -0xE90, 112),
        Weapon::RockDrill => (5, 64, 32, -0x12E0, 113),
        Weapon::Katana => (10, 40, 20, -0xF20, 114),
        Weapon::Handgun => (6, 78, 39, -0x1600, 108),
        Weapon::HuntingRifle => (7, 96, 48, -0x1180, 109),
        Weapon::Shotgun => (8, 114, 57, -0x1600, 110),
        Weapon::HyperBlaster => (9, 132, 66, -0x1610, 111),
    };
    Equip { info, first_anim, first_keyframes, attack_height, animation_file }
}

/// The weapon Harry holds: its info and its 10 keyframe entries (all empty with no weapon), and the weapon whose sounds
/// and animation file were last loaded (none at first).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub info: WeaponInfo,
    pub keyframes: Vec<AttackKeyframes>,
    pub loaded: Option<Weapon>,
}

impl Held {
    /// The held weapon's keyframe entry `entry`'s first and last keyframes (0 past its entries, as with no weapon).
    pub fn first_keyframe(&self, entry: usize) -> i16 {
        self.keyframes.get(entry).map_or(0, |k| k.first)
    }

    pub fn last_keyframe(&self, entry: usize) -> i16 {
        self.keyframes.get(entry).map_or(0, |k| k.last)
    }
}

/// What equipping a weapon changed for Harry's own parts to take: the weapon, its entries and height, its 20 anim
/// entries (Harry's statuses 56-75; none past the table), and whether it is another weapon than the one last loaded
/// (its sounds and animation file then to load).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Equipped {
    pub weapon: Weapon,
    pub equip: Equip,
    pub anims: Vec<Option<CharacterAnim>>,
    pub changed: bool,
}

// ---- The hit sounds and the motor weapons' sounds (combat.rs:778-990) ---------------------------------------------

/// One, and the level above which a weapon's looping sound plays (256.0).
const ONE: i32 = 4096;
const LOOP_PLAYING: i32 = 256 * ONE;

/// The sound effects: the motor weapons' loops (cutting, the chainsaw's motor, the rock drill's motor, drilling), the
/// hits (the knife's and katana's; the pipe's, hammer's and axe's; a bullet's; a kick, a stomp or a motor weapon with
/// its motor off), the padlock hit.
const CUT_SOUND: i32 = 1300;
const CHAINSAW_MOTOR_SOUND: i32 = 1301;
const DRILL_MOTOR_SOUND: i32 = 1302;
const DRILL_SOUND: i32 = 1303;
const BLADE_HIT_SOUND: i32 = 1297;
const HEAVY_HIT_SOUND: i32 = 1296;
const BULLET_HIT_SOUND: i32 = 1286;
const BLOW_SOUND: i32 = 1316;
pub(super) const PADLOCK_HIT_SOUND: i32 = 1392;

/// A sound's flag that changes it as it plays instead of starting it.
const UPDATE: i32 = 4;

/// A hit's loudness.
const HIT_LOUDNESS: i32 = 192;

/// The motor weapons' looping sounds: cutting, the chainsaw's motor, the rock drill's motor, drilling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loop {
    Cut,
    ChainsawMotor,
    DrillMotor,
    Drilling,
}

/// The motor sounds playing (`Motor::flags`): the chainsaw's motor, the rock drill's, drilling.
const CHAINSAW_MOTOR: u8 = 1;
const DRILL_MOTOR: u8 = 2;
const DRILLING: u8 = 4;

/// The motor weapons' sounds: the map they were set up in, the motor's volume (0-32, down to silence while it fades
/// out) and its variant (the volume less 32 while it fades), which sounds play (`CHAINSAW_MOTOR`, `DRILL_MOTOR`,
/// `DRILLING`), and the levels of the cutting sound, the motors and the drilling (4.12; above 256 they play).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Motor {
    pub map: i32,
    pub volume: i8,
    pub variant: i8,
    pub flags: u8,
    pub cut_level: i32,
    pub level: i32,
    pub drill_level: i32,
}

impl Motor {
    /// A motor weapon's engine runs: the motors' level above 256.
    pub fn running(&self) -> bool {
        self.level > LOOP_PLAYING
    }
}

/// Sound `sound` played at `at` with `loudness`, when sounds are heard.
pub(super) fn play(w: &mut World, s: Option<&mut Services<'_>>, sound: i32, at: [i32; 3], loudness: i32) {
    if let Some(s) = s {
        crate::sound::requests::play_at(w, s, sound, at, loudness, 0);
    }
}

/// The sound of attack `attack` hitting something at `at` (combat.rs:950-975): the knife's and katana's, the pipe's,
/// hammer's and axe's, a bullet's, a kick's or stomp's; a motor weapon's is the cutting sound while its motor runs, else
/// a blow's. The Hyper Blaster makes none.
pub(super) fn play_hit_sound(w: &mut World, mut s: Option<&mut Services<'_>>, at: [i32; 3], attack: i32) {
    let id = match attack {
        0 | 6 | 10 | 16 | 20 | 26 => BLADE_HIT_SOUND,
        1 | 4 | 7 | 11 | 14 | 17 | 21 | 24 | 27 => HEAVY_HIT_SOUND,
        attack::HANDGUN | attack::HUNTING_RIFLE | attack::SHOTGUN => BULLET_HIT_SOUND,
        attack::ROCK_DRILL | attack::CHAINSAW | attack::CHAINSAW_HOLD | attack::CHAINSAW_MULTI_TAP if w.combat.motor.running() => {
            set_cut_sound(w, s.as_deref_mut(), 128);
            0
        }
        attack::ROCK_DRILL
        | attack::CHAINSAW
        | attack::CHAINSAW_HOLD
        | attack::CHAINSAW_MULTI_TAP
        | attack::KICK
        | attack::STOMP => BLOW_SOUND,
        _ => 0,
    };
    if id != 0 {
        play(w, s, id, at, HIT_LOUDNESS);
    }
}

/// The level of looping sound `sound` set from `volume` (256ths): 1-255 plays it at that volume, more at full volume, 0
/// stops it, a negative volume fades it out over time (a frame that takes no time stops it). `variant` goes with the
/// sound: as its flags when it starts, as its pitch while it plays (none for the cutting sound). Whether it plays
/// (combat.rs:900-948).
pub fn set_weapon_loop(w: &mut World, s: Option<&mut Services<'_>>, sound: Loop, volume: i32, variant: i32) -> bool {
    let (id, variant) = match sound {
        Loop::Cut => (CUT_SOUND, 0),
        Loop::ChainsawMotor => (CHAINSAW_MOTOR_SOUND, variant),
        Loop::DrillMotor => (DRILL_MOTOR_SOUND, variant),
        Loop::Drilling => (DRILL_SOUND, variant),
    };
    let m = &w.combat.motor;
    let old = match sound {
        Loop::Cut => m.cut_level,
        Loop::ChainsawMotor | Loop::DrillMotor => m.level,
        Loop::Drilling => m.drill_level,
    };
    let starting = old == 0;
    let dt = w.clock.delta_time;
    let volume = if dt == 0 { 0 } else { volume };
    let new = if volume > 255 {
        511 * ONE
    } else if volume > 0 {
        (volume << 12) + LOOP_PLAYING
    } else if volume == 0 {
        0
    } else {
        old.wrapping_sub(dt.wrapping_shl(9)).max(0)
    };
    let loudness = if new > LOOP_PLAYING { (new - LOOP_PLAYING) >> 12 } else { 0 };
    if let Some(s) = s {
        let at = w.harry.position;
        if new == 0 {
            crate::sound::requests::stop(w, s, id);
        } else if starting {
            crate::sound::requests::play_at(w, s, id, at, loudness, variant);
        } else {
            crate::sound::requests::play_at_with_pitch(w, s, id, at, loudness, UPDATE, variant);
        }
    }
    let m = &mut w.combat.motor;
    match sound {
        Loop::Cut => m.cut_level = new,
        Loop::ChainsawMotor | Loop::DrillMotor => m.level = new,
        Loop::Drilling => m.drill_level = new,
    }
    new > LOOP_PLAYING
}

/// The cutting sound (a motor weapon in flesh) set to `volume`.
pub fn set_cut_sound(w: &mut World, s: Option<&mut Services<'_>>, volume: i32) {
    set_weapon_loop(w, s, Loop::Cut, volume, 0);
}

/// The rock drill's drilling sound set to `volume`, with `variant`.
pub fn set_drill_sound(w: &mut World, s: Option<&mut Services<'_>>, volume: i32, variant: i32) {
    set_weapon_loop(w, s, Loop::Drilling, volume, variant);
}

/// The motor's sound, the chainsaw's (`chainsaw`) or the rock drill's, set to `volume` with `variant`; while it plays,
/// the controller shakes with it.
pub fn set_motor_sound(w: &mut World, s: Option<&mut Services<'_>>, chainsaw: bool, volume: i32, variant: i32) {
    let sound = if chainsaw { Loop::ChainsawMotor } else { Loop::DrillMotor };
    if set_weapon_loop(w, s, sound, volume, variant) {
        crate::input::motor_weapon(w, chainsaw);
    }
}

/// The motor weapons' looping sounds off: the cutting sound, both motors, the drilling.
pub fn stop_weapon_sounds(w: &mut World, mut s: Option<&mut Services<'_>>) {
    set_cut_sound(w, s.as_deref_mut(), 0);
    set_motor_sound(w, s.as_deref_mut(), false, 0, 0);
    set_motor_sound(w, s.as_deref_mut(), true, 0, 0);
    set_drill_sound(w, s, 0, 0);
}

/// The motor weapons' sounds stepped for weapon `weapon` (the rock drill, else taken as the chainsaw) by `step`
/// (the original's motor-weapon sound step): -1 resets them (silent, the motor's power cleared); 0 starts the motor at full
/// volume; 1 starts the rock drill's drilling; 2 fades the motor out by the frame's time (at silence the power and
/// Harry's attack cleared); 3 stops the rock drill's motor if it isn't drilling; 4 keeps them playing (set up again
/// after a map change).
pub fn step_motor_sounds(w: &mut World, mut s: Option<&mut Services<'_>>, weapon: i32, step: i8) {
    let drill = weapon == attack::ROCK_DRILL;
    let map = w.save.map;
    match step {
        -1 => {
            let m = &mut w.combat.motor;
            (m.map, m.variant, m.flags, m.volume) = (map, 0, 0, 32);
            stop_weapon_sounds(w, s);
            w.harry.gas_timer = 0;
        }
        0 => {
            let m = &mut w.combat.motor;
            (m.map, m.variant, m.volume) = (map, 0, 32);
            set_motor_sound(w, s.as_deref_mut(), !drill, 32, 0);
            set_cut_sound(w, s, 0);
            w.combat.motor.flags |= if drill { DRILL_MOTOR } else { CHAINSAW_MOTOR };
        }
        1 => {
            if drill {
                let m = w.combat.motor;
                set_drill_sound(w, s, m.volume as u8 as i32, m.variant as i32);
                w.combat.motor.flags |= DRILLING;
            }
        }
        2 => {
            if w.combat.motor.volume != 0 {
                let fade = if w.clock.delta_time / 68 == 0 { 1 } else { w.clock.delta_time / 68 };
                let m = &mut w.combat.motor;
                m.volume = (m.volume as i32).wrapping_sub(fade) as i8;
                m.variant = (m.volume as i32 - 32) as i8;
                m.volume = (m.volume as i32).clamp(0, 32) as i8;
                set_motor_sound(w, s.as_deref_mut(), !drill, 0, 0);
                set_cut_sound(w, s.as_deref_mut(), -1);
                if drill {
                    let m = w.combat.motor;
                    set_drill_sound(w, s.as_deref_mut(), m.volume as u8 as i32, m.variant as i32);
                }
                if w.combat.motor.volume == 0 {
                    stop_weapon_sounds(w, s);
                    let m = &mut w.combat.motor;
                    (m.flags, m.variant) = (0, 0);
                    w.harry.gas_timer = 0;
                    w.combat.harry.phase = 0;
                }
            }
        }
        3 => {
            let flags = w.combat.motor.flags;
            if flags & DRILL_MOTOR != 0 && flags & DRILLING == 0 {
                set_motor_sound(w, s.as_deref_mut(), false, 0, 0);
                set_cut_sound(w, s, 0);
                w.harry.gas_timer = 0;
                w.combat.motor.flags = w.combat.motor.flags.wrapping_sub(DRILL_MOTOR);
            }
        }
        4 => {
            if map != w.combat.motor.map {
                let m = &mut w.combat.motor;
                (m.map, m.variant, m.volume) = (map, 0, 32);
                // The weapon's own number for the rock drill: its motor's bit.
                m.flags = if drill { weapon as u8 | DRILLING } else { CHAINSAW_MOTOR };
            }
            let m = w.combat.motor;
            set_motor_sound(w, s.as_deref_mut(), !drill, m.volume as u8 as i32, m.variant as i32);
            if drill {
                set_drill_sound(w, s.as_deref_mut(), m.volume as u8 as i32, m.variant as i32);
            }
            set_cut_sound(w, s, -1);
        }
        _ => {}
    }
}

// ---- Equipping ------------------------------------------------------------------------------------------------------

/// Harry set up for the weapon attack `weapon_attack` he holds (combat.rs:1396-1450): no target; the weapon's info and
/// its 10 keyframe entries held. With no weapon only the empty info (entry 0) is held and nothing returned; an attack
/// that is not a weapon's tap changes nothing. What it changed for Harry's own parts otherwise.
pub fn equip_weapon(w: &mut World, weapon_attack: i32) -> Option<Equipped> {
    w.harry.target = None;
    let tables = &w.data.tables3d;
    let held = &mut w.combat.held;
    if weapon_attack == attack::NONE {
        held.info = tables.weapon_infos.first().copied().unwrap_or_default();
        return None;
    }
    let weapon = Weapon::from_id(weapon_attack)?;
    let equip = equip(weapon);
    held.info = tables.weapon_infos.get(equip.info).copied().unwrap_or_default();
    held.keyframes = (0..WEAPON_KEYFRAMES)
        .map(|i| tables.weapon_keyframes.get(equip.first_keyframes + i).copied().unwrap_or_default())
        .collect();
    let anims = (0..WEAPON_ANIMS).map(|i| tables.weapon_anims.get(equip.first_anim + i).cloned()).collect();
    let changed = held.loaded != Some(weapon);
    held.loaded = Some(weapon);
    Some(Equipped { weapon, equip, anims, changed })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weapons_by_number_and_attack() {
        for w in Weapon::ALL {
            assert_eq!(Weapon::from_id(w.id()), Some(w));
            assert_eq!(Weapon::of_attack(w.id()), Some(w));
        }
        assert_eq!(Weapon::from_id(3), None);
        assert_eq!(Weapon::of_attack(attack::CHAINSAW_HOLD), Some(Weapon::Chainsaw));
        assert_eq!(Weapon::of_attack(attack::ROCK_DRILL_MULTI_TAP), Some(Weapon::RockDrill));
        assert_eq!(Weapon::of_attack(attack::KICK), None);
        assert_eq!(Weapon::of_attack(attack::NONE), None);
        assert_eq!(Weapon::of_attack(attack::HANDGUN + attack::HOLD), None);
        assert!(Weapon::Handgun.is_gun() && !Weapon::KitchenKnife.is_gun());
        assert!(Weapon::Chainsaw.is_motor() && Weapon::RockDrill.is_motor() && !Weapon::Katana.is_motor());
    }

    /// The Hyper Blaster's 20 anim entries run 2 past the table's 150: the last two are none.
    #[test]
    fn every_weapon_takes_its_entries() {
        for w in Weapon::ALL {
            let e = equip(w);
            assert!(e.first_keyframes + WEAPON_KEYFRAMES <= 76, "{w:?}");
            assert!(e.info >= 1 && e.info <= 10, "{w:?}");
        }
        let e = equip(Weapon::HyperBlaster);
        assert_eq!(e.first_anim + WEAPON_ANIMS, 152);
    }
}
