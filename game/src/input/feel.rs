// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The controller feel's note and its names (the owner's tuning, Version 1's feel.rs and feel_game.rs; the owner, Nov
//! 15: "our rumble feel, I want it back"): which of the game's vibrations each motor plays, so the controller can play
//! each one as the owner tuned it. The game keeps deciding when it vibrates and how hard (its patterns, unchanged); the
//! note only says what each motor's level is. Nothing of the game's rules reads it.
//!
//! - `Note` (kept in `Vibration`): what starts the next pattern where one pattern plays for several things (`Cause`,
//!   named by the game's code just before it starts the shared rumble, Cybil's shot and the UFO ending's); each motor's
//!   pattern and cause at the frame's mix (the run that raised the level the mix takes, the first of equal ones, as
//!   the mix's own test); and the starts that began a running pattern, counted, with the last one's pattern and cause.
//! - `VIBRATIONS`: the owner's vibrations by the game's patterns, causes and weapons (his feel file's keys), the last
//!   for every other one; `which` names the one a motor plays. `SOUNDS`: the game's sounds his feel puts on the
//!   controller, by the game's sound numbers, the menus' own among them (the owner, Nov 26: "you can feel the menu as
//!   you move between it"), every footstep the game plays (the owner, Nov 27: no ground silent in the grips); `LIKE`:
//!   the ground whose line a later footstep plays until it has its own.
//!
//! Who decided the numbers: the patterns, weapons and sound numbers are the game's (its vibration patterns, Harry's
//! weapon attacks, its sound effect table); which vibration is which is the owner's list (Version 1's `VIBS`, his
//! feel file's keys).

use crate::World;

/// What starts a pattern that plays for several things (0: the pattern says what it is).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cause {
    #[default]
    None,
    /// A monster grabs or holds Harry down (the shared rumble).
    Grabbed,
    /// A machine runs: the school's boiler, the drawbridge, the hospital's generators, Nowhere's (the shared rumble).
    Machine,
    /// The ground cracks open (the shared rumble).
    Ground,
    /// Cybil shoots (a melee hit's pattern).
    Cybil,
    /// An ending (the shared rumble; the UFO ending's Harry-hurt pattern).
    Ending,
}

/// A pattern as the note names it: the game's pattern number and what started it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Started {
    pub pattern: u8,
    pub cause: Cause,
}

/// The feel's note beside the vibration (never read by the game's rules).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    /// What starts the next pattern (taken by the next start).
    pub next_cause: Cause,
    /// Each motor's pattern at the frame's mix (small's, large's; none: still, or a level no start named).
    pub owners: [Option<Started>; 2],
    /// The starts that began a running pattern, counted (wrapping), and the last one.
    pub begun: u32,
    pub last_begun: Started,
}

/// The next pattern started is for `cause` (the feel's note only).
pub fn because(w: &mut World, cause: Cause) {
    w.vibration.feel.next_cause = cause;
}

/// One of the owner's vibrations: his feel file's key, the game's patterns it plays, what starts it where a pattern
/// plays for several things, and the weapons (Harry's weapon attacks less their hold and multi-tap) it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vibration {
    pub key: &'static str,
    pub patterns: &'static [u8],
    pub cause: Cause,
    pub weapons: &'static [u8],
}

const V: Vibration = Vibration { key: "", patterns: &[], cause: Cause::None, weapons: &[] };

/// The owner's vibrations (Version 1's list, his feel file's keys). A gun's shot is one pattern (5) for every gun; a
/// melee weapon's first hit pattern 6 or 7 (the attack's kind); a motor weapon running 21; each weapon has its own feel,
/// the one Harry holds playing. The shared rumble (9) by what starts it; the heartbeat by Harry's health (12-17); the
/// last for every other one.
pub const VIBRATIONS: [Vibration; 25] = [
    Vibration { key: "handgun", patterns: &[5], weapons: &[32], ..V },
    Vibration { key: "shotgun", patterns: &[5], weapons: &[34], ..V },
    Vibration { key: "rifle", patterns: &[5], weapons: &[33], ..V },
    Vibration { key: "hyper-blaster", patterns: &[5], weapons: &[35], ..V },
    Vibration { key: "knife", patterns: &[7], weapons: &[0], ..V },
    Vibration { key: "steel-pipe", patterns: &[6], weapons: &[1], ..V },
    Vibration { key: "hammer", patterns: &[6], weapons: &[4], ..V },
    Vibration { key: "axe", patterns: &[7], weapons: &[7], ..V },
    Vibration { key: "katana", patterns: &[7], weapons: &[6], ..V },
    Vibration { key: "kick", patterns: &[6], weapons: &[8, 9], ..V },
    Vibration { key: "chainsaw", patterns: &[21, 7], weapons: &[5], ..V },
    Vibration { key: "rock-drill", patterns: &[21, 7], weapons: &[2], ..V },
    Vibration { key: "grabbed", patterns: &[9], cause: Cause::Grabbed, ..V },
    Vibration { key: "hit", patterns: &[10], ..V },
    Vibration { key: "heartbeat-60", patterns: &[12, 13], ..V },
    Vibration { key: "heartbeat-30", patterns: &[15, 14], ..V },
    Vibration { key: "heartbeat-near-death", patterns: &[17, 16], ..V },
    Vibration { key: "stumble", patterns: &[19], ..V },
    Vibration { key: "machines", patterns: &[9], cause: Cause::Machine, ..V },
    Vibration { key: "lockers", patterns: &[18], ..V },
    Vibration { key: "ground", patterns: &[9], cause: Cause::Ground, ..V },
    Vibration { key: "flauros", patterns: &[8], ..V },
    Vibration { key: "cybil", patterns: &[6], cause: Cause::Cybil, ..V },
    Vibration { key: "endings", patterns: &[9, 10], cause: Cause::Ending, ..V },
    Vibration { key: "other", ..V },
];

/// The last vibration: every other one.
pub const OTHER: usize = VIBRATIONS.len() - 1;
/// The guns' vibrations (the first four; their R2 lines too).
pub const GUNS: usize = 4;

/// The weapon of Harry's weapon attack `attack` (its hold and multi-tap the weapon's own; none for -1).
pub fn weapon_of(attack: i8) -> Option<u8> {
    match attack {
        a if a < 0 => None,
        a if a < 30 => Some(a as u8 % 10),
        a => Some(a as u8),
    }
}

/// The vibration pattern `s` plays with weapon `held`: its cause's own; else the held weapon's own when it plays that
/// pattern, else the first with no cause that plays it (a shot with no gun held: the handgun's), else the first that
/// plays it, else `OTHER`.
pub fn which(s: Started, held: Option<u8>) -> usize {
    if s.cause != Cause::None
        && let Some(k) = VIBRATIONS.iter().position(|v| v.cause == s.cause)
    {
        return k;
    }
    let plays = |k: &usize| VIBRATIONS[*k].patterns.contains(&s.pattern);
    let own = (0..VIBRATIONS.len()).filter(plays).find(|&k| held.is_some_and(|w| VIBRATIONS[k].weapons.contains(&w)));
    own.or_else(|| (0..VIBRATIONS.len()).filter(plays).find(|&k| VIBRATIONS[k].cause == Cause::None))
        .or_else(|| (0..VIBRATIONS.len()).find(plays))
        .unwrap_or(OTHER)
}

/// The gun (a `VIBRATIONS` index under `GUNS`) that is weapon `held`.
pub fn gun_of(held: Option<u8>) -> Option<usize> {
    (0..GUNS).find(|&k| held.is_some_and(|w| VIBRATIONS[k].weapons.contains(&w)))
}

/// One of the game's sounds the owner's feel can put on the controller: his feel file's key, the game's sound number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sound {
    pub key: &'static str,
    pub id: u16,
}

/// The sounds (Version 1's list): the radio's, Harry's footsteps (concrete, grass, metal and three floors the game's
/// code doesn't name), the weapons' shots, reloads, empty clicks, swings and hits, Harry hurt and stumbling; then the
/// menus' (the owner's, Nov 26): every menu's cursor, confirm and cancel, and the title's start of a game (New Game's
/// difficulty chosen, Continue, Load); then the footsteps of the places that sound otherwise (the owner, Nov 27),
/// so every footstep the game plays (chars/footsteps.rs `footstep_sound`) has a line. The same keys and order as SH
/// Studio's list (its frontend/src/feel.rs `SOUNDS`).
pub const SOUNDS: [Sound; 45] = [
    Sound { key: "radio-static", id: 1322 },
    Sound { key: "radio-interference", id: 1321 },
    Sound { key: "handgun", id: 1283 },
    Sound { key: "shotgun", id: 1287 },
    Sound { key: "rifle", id: 1290 },
    Sound { key: "hyper-blaster", id: 1299 },
    Sound { key: "step-concrete", id: 1311 },
    Sound { key: "step-grass", id: 1312 },
    Sound { key: "step-metal", id: 1332 },
    Sound { key: "step-floor-a", id: 1313 },
    Sound { key: "step-floor-b", id: 1330 },
    Sound { key: "step-floor-c", id: 1331 },
    Sound { key: "handgun-reload", id: 1284 },
    Sound { key: "handgun-empty", id: 1285 },
    Sound { key: "shotgun-reload", id: 1288 },
    Sound { key: "shotgun-empty", id: 1289 },
    Sound { key: "rifle-reload", id: 1291 },
    Sound { key: "rifle-empty", id: 1292 },
    Sound { key: "bullet-hit", id: 1286 },
    Sound { key: "knife-swing", id: 1293 },
    Sound { key: "pipe-swing", id: 1294 },
    Sound { key: "axe-swing", id: 1295 },
    Sound { key: "katana-swing", id: 1298 },
    Sound { key: "blade-hit", id: 1297 },
    Sound { key: "heavy-hit", id: 1296 },
    Sound { key: "blow", id: 1316 },
    Sound { key: "chainsaw", id: 1301 },
    Sound { key: "drill", id: 1303 },
    Sound { key: "drill-motor", id: 1302 },
    Sound { key: "cut", id: 1300 },
    Sound { key: "hurt", id: 1326 },
    Sound { key: "stumble", id: 1314 },
    Sound { key: "stumble-2", id: 1333 },
    Sound { key: "menu-move", id: 1305 },
    Sound { key: "menu-confirm", id: 1307 },
    Sound { key: "menu-cancel", id: 1306 },
    Sound { key: "game-start", id: 1281 },
    // Where each is heard (footstep_sound): the fallen tree by the gas station; the same two stretches of the other
    // world's town, the first time and later; by the bus and in some rooms off the old town's streets; the
    // lighthouse's stairs and floors; two doorways of the other world's town; five doorways of the resort town in the
    // nightmare; Annie's Bar when Harry is back.
    Sound { key: "step-1389", id: 1389 },
    Sound { key: "step-1543", id: 1543 },
    Sound { key: "step-1557", id: 1557 },
    Sound { key: "step-1388", id: 1388 },
    Sound { key: "step-1346", id: 1346 },
    Sound { key: "step-1565", id: 1565 },
    Sound { key: "step-1600", id: 1600 },
    Sound { key: "step-1608", id: 1608 },
];

/// Each later footstep and the ground among the first six whose recording it sounds most like: one with no line of
/// its own in the feel plays that ground's line, as it is tuned (the owner, Nov 27: "a new sound with no line of its
/// own follows its nearest ground's line"). Heard side by side: the deep knocks of a floor (1389, 1388, 1565, 1600,
/// 1608) like other floor B's, the bright, ringing clinks (1543, 1557, 1346) like metal's. SH Studio's is the same.
pub const LIKE: [(&str, &str); 8] = [
    ("step-1389", "step-floor-b"),
    ("step-1543", "step-metal"),
    ("step-1557", "step-metal"),
    ("step-1388", "step-floor-b"),
    ("step-1346", "step-metal"),
    ("step-1565", "step-floor-b"),
    ("step-1600", "step-floor-b"),
    ("step-1608", "step-floor-b"),
];

/// `LIKE` as places in `SOUNDS`: each later footstep's and its ground's.
pub fn like() -> impl Iterator<Item = (usize, usize)> {
    let at = |key: &str| SOUNDS.iter().position(|s| s.key == key).expect("a key of SOUNDS");
    LIKE.iter().map(move |&(step, ground)| (at(step), at(ground)))
}

/// What the controller plays after a step, as the note names it: the game's own VIBRATION on, each motor's vibration
/// (`VIBRATIONS` indexes: small's, large's; none: still), the starts begun (counted) and the vibration the last one
/// began, and the gun Harry holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moment {
    pub on: bool,
    pub parts: [Option<usize>; 2],
    pub begun: u32,
    pub last_begun: usize,
    pub gun: Option<usize>,
}

/// The moment after the last step.
pub fn moment(w: &World) -> Moment {
    let held = weapon_of(w.items.weapon.attack);
    let note = &w.vibration.feel;
    let motor = [w.vibration.small, w.vibration.large != 0];
    let parts = std::array::from_fn(|a| motor[a].then(|| note.owners[a].filter(|s| s.pattern != 0).map_or(OTHER, |s| which(s, held))));
    Moment {
        on: w.options.vibration != 0,
        parts,
        begun: note.begun,
        last_begun: which(note.last_begun, held),
        gun: gun_of(held),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(pattern: u8, cause: Cause) -> Started {
        Started { pattern, cause }
    }

    /// Every later footstep is in the list and plays like one of the first six grounds; each sound once.
    #[test]
    fn the_footsteps_lines() {
        let grounds = ["step-concrete", "step-grass", "step-metal", "step-floor-a", "step-floor-b", "step-floor-c"];
        for (step, ground) in like() {
            assert!(SOUNDS[step].key.starts_with("step-") && !grounds.contains(&SOUNDS[step].key));
            assert!(grounds.contains(&SOUNDS[ground].key), "{}", SOUNDS[ground].key);
        }
        assert_eq!(like().count(), SOUNDS.iter().filter(|s| s.key.starts_with("step-")).count() - grounds.len());
        for (i, s) in SOUNDS.iter().enumerate() {
            assert!(SOUNDS[..i].iter().all(|o| o.key != s.key && o.id != s.id), "{} twice", s.key);
        }
    }

    /// Each pattern names the owner's vibration: a shot the gun held's, a hit the weapon's, the shared rumble by its
    /// cause, Cybil's shot hers, the heartbeat by its pattern, anything else the last.
    #[test]
    fn which_vibration() {
        let key = |p, c, held| VIBRATIONS[which(s(p, c), held)].key;
        assert_eq!(key(5, Cause::None, Some(34)), "shotgun");
        assert_eq!(key(5, Cause::None, Some(35)), "hyper-blaster");
        assert_eq!(key(5, Cause::None, None), "handgun");
        assert_eq!(key(7, Cause::None, Some(0)), "knife");
        assert_eq!(key(7, Cause::None, Some(5)), "chainsaw");
        assert_eq!(key(21, Cause::None, Some(2)), "rock-drill");
        assert_eq!(key(6, Cause::None, Some(8)), "kick");
        assert_eq!(key(6, Cause::None, Some(9)), "kick");
        assert_eq!(key(6, Cause::Cybil, Some(1)), "cybil");
        assert_eq!(key(9, Cause::Grabbed, None), "grabbed");
        assert_eq!(key(9, Cause::Machine, None), "machines");
        assert_eq!(key(9, Cause::Ground, None), "ground");
        assert_eq!(key(9, Cause::None, None), "grabbed", "the shared rumble with no cause: the first that plays it");
        assert_eq!(key(10, Cause::Ending, None), "endings");
        assert_eq!(key(10, Cause::None, None), "hit");
        assert_eq!(key(13, Cause::None, None), "heartbeat-60");
        assert_eq!(key(16, Cause::None, None), "heartbeat-near-death");
        assert_eq!(key(18, Cause::None, None), "lockers");
        assert_eq!(key(4, Cause::None, None), "other");
        assert_eq!(weapon_of(-1), None);
        assert_eq!((weapon_of(12), weapon_of(25), weapon_of(33)), (Some(2), Some(5), Some(33)));
        assert_eq!((gun_of(Some(33)), gun_of(Some(1)), gun_of(None)), (Some(2), None, None));
    }

    /// The note follows the game's own starts: each motor's pattern at the mix, the starts begun, the cause taken by
    /// the next start only; the game's own vibration state is the same with or without the note's cause.
    #[test]
    fn the_note_follows_the_game() {
        use crate::data::{GameData, VibrationStep};
        let mut w = World::default();
        // Pattern 1: a start (kind 0) to a motor step (kind 4) on the large motor; pattern 3: the same on the small.
        let start = |next: i32| VibrationStep { kind: 0, next, group: 1, key: 0, ..VibrationStep::default() };
        let motor = |actuator: u8| VibrationStep { kind: 4, next: -1, actuator, mask: 0xFFFF, ..VibrationStep::default() };
        let steps = vec![VibrationStep::default(), start(2), motor(1), VibrationStep { group: 3, ..start(4) }, motor(0)];
        w.data = std::sync::Arc::new(GameData { vibration_steps: steps, ..GameData::default() });
        w.options.vibration = 1;
        crate::input::update_vibration(&mut w);
        crate::input::motors::let_run(&mut w.vibration);
        because(&mut w, Cause::Machine);
        crate::input::start_pattern(&mut w, 1);
        crate::input::start_pattern(&mut w, 3);
        crate::input::update_vibration(&mut w);
        let n = &w.vibration.feel;
        assert_eq!(n.begun, 2);
        assert_eq!(n.last_begun, s(3, Cause::None), "the cause was taken by the first start only");
        assert_eq!(n.owners, [Some(s(3, Cause::None)), Some(s(1, Cause::Machine))]);
        assert!(w.vibration.small && w.vibration.large != 0);
        let m = moment(&w);
        assert_eq!((m.on, m.parts, m.begun), (true, [Some(OTHER), Some(18)], 2));
        // The game's own state is the note's alone apart.
        let mut plain = w.vibration.clone();
        plain.feel = Note::default();
        let mut again = World { data: w.data.clone(), ..World::default() };
        again.options.vibration = 1;
        crate::input::update_vibration(&mut again);
        crate::input::motors::let_run(&mut again.vibration);
        crate::input::start_pattern(&mut again, 1);
        crate::input::start_pattern(&mut again, 3);
        crate::input::update_vibration(&mut again);
        again.vibration.feel = Note::default();
        for r in &mut plain.runs {
            r.cause = Cause::None;
        }
        assert_eq!(plain, again.vibration);
    }
}
