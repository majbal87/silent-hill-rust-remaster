// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Hanged Scratcher, of the sewers (map5_s00 and map6_s03 hold copies of the same code, but for where the ceiling
//! ends: `CEILING_ENDS`, the two places' numbers, read by the one rule `no_ceiling`).
//!
//! A long-armed creature that hangs upside down from the ceiling and drops on Harry, or prowls the floor. Hanging, it
//! waits for Harry to pass under it within a metre and in its sight (`hang`); hanging still (`hang_still`) it wakes as
//! he comes near, crawls along the ceiling toward him (`crawl`) and strikes down from right above (`strike`); where the
//! ceiling ends it falls (`fall`). On the floor it stands about (`idle`: at random, more often near Harry, it starts
//! toward him), waits unseen until it is on screen or Harry is near and in sight (`lie_in_wait`), walks toward him
//! (`walk_to_harry`), turning to a heading with a clear line of sight when walls block its way, and swipes at him from
//! close in front (`swipe`, while no other of its group swipes). Some appear by a scripted entrance (`enter`): jumping
//! down from a wall or the ceiling, or rising from water. Hit, it recoils hanging (`hit_hanging`) or standing
//! (`hit_standing`); wounded it drops from the ceiling (`drop_wounded`) or drags itself along the floor (`wounded`),
//! and dies (`die`).
//!
//! Each frame (`update`): set up when new, the frame's hits taken, its control state run, the move made, its animation
//! played at the speeds its states and the difficulty set (written into the running place's anim table as it plays,
//! `chars.map_anims`, by the name `hanged_scratcher`), its collision shape from the animation's keyframes (`keyframes`
//! beside its anim table, `Map::kind_tables`), its cries and steps.
//!
//! Each Hanged Scratcher's own values are its `HangedScratcher` (its character's kind state); what the place's Hanged
//! Scratchers share is `Shared` (`Chars`' field `hanged_scratchers`, cleared as the place's file is read: both falls'
//! animation pace). They share with every enemy of the place the group flags' word (`enemy::group_flags`: one of them
//! swiping or striking holds the others back).
//!
//! Facts: the translation's actor/enemy/hanged_scratcher.rs, the same in both places but for `no_ceiling`, confirmed on
//! the player's disc: the two places' copies of its code read instruction by instruction, every difference but the
//! ceiling only where in the file an instruction jumps, calls or reads a table.
//!
//! Fixed numbers here, who decided them: the game's own, all.

use engine::Services;
use engine::named::Value;

use super::enemy::{self, anim, approach, box_on_screen, deg, length_xz, q12, roll, set_animation, set_shape, this_frame};
use super::{Character, KindState, NO_RADIO_STATIC, mark_enemy_killed, npc, with_space};
use crate::anim::{self, Duration, Pose};
use crate::combat;
use crate::effects::blood;
use crate::environment::{DARK, FLASHLIGHT_ALLOWED};
use crate::maths::{self, Transform, wrap_signed};
use crate::physics::movement::{blend_shape, move_character, turn_shape_offsets};
use crate::physics::{STATE_2, STATE_4, STATE_IGNORE};
use crate::records::maps::ShapeKeyframe;
use crate::sound::requests;
use crate::World;

/// Its anim table's name among the running place's (`npc::table_named`), and its tables' beside it.
const CHARACTER: &str = "hanged_scratcher";

/// Its collision keyframes among those tables: one table of 99 rows in the place's file, its animations' stretches
/// lying one after another (the game's code reads across them as one table: `R_*` name each stretch's first row).
const KEYFRAMES: &str = "keyframes";

/// A Hanged Scratcher's own values: its flags; the control states' timer (4096ths of a second); the heading it turns
/// to; the anim status whose keyframes its shape last followed; its own step this frame (x, z); where it was set up;
/// its heading at the last frame's animation; its cry's timer (below zero, the time to its cry of pain; above, the time
/// it keeps quiet after a cry); the step sounds played in this stretch of its animation (while it jumps down from a
/// wall, how many of its three steps have sounded); a word only control state 16 reads (no code writes it); the time
/// before it may call again; its run and walk speeds (4096ths of a metre a second).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HangedScratcher {
    pub flags: i16,
    pub timer: u16,
    pub target_heading: i16,
    pub shape_from: u8,
    pub step_x: i16,
    pub step_z: i16,
    pub home_x: i32,
    pub home_z: i32,
    pub last_heading: i16,
    pub cry_timer: i16,
    pub step_2: u8,
    pub step_1: u8,
    pub signal: i32,
    pub call_timer: i16,
    pub run_speed: u16,
    pub walk_speed: u16,
}

impl HangedScratcher {
    fn has(&self, flag: i16) -> bool {
        self.flags & flag != 0
    }

    fn raise(&mut self, flag: i16) {
        self.flags |= flag;
    }

    fn lower(&mut self, flag: i16) {
        self.flags &= !flag;
    }
}

/// What the place's Hanged Scratchers share: both falls' animation pace (keyframes a second, 4.12; `fall` and
/// `drop_wounded` set it, `animate` reads it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shared {
    pub fall_anim_speed: i32,
}

/// Its own values (all cleared while it has none yet).
fn st(c: &Character) -> HangedScratcher {
    match c.kind_state {
        KindState::HangedScratcher(st) => st,
        _ => HangedScratcher::default(),
    }
}

/// Its own values to change (made, all cleared, when it has none yet).
fn st_mut(c: &mut Character) -> &mut HangedScratcher {
    if !matches!(c.kind_state, KindState::HangedScratcher(_)) {
        c.kind_state = KindState::HangedScratcher(HangedScratcher::default());
    }
    match &mut c.kind_state {
        KindState::HangedScratcher(st) => st,
        _ => unreachable!("made a Hanged Scratcher's just above"),
    }
}

/// Its values on the named line (`hanged_scratcher.<value>`).
pub(super) fn named(st: &HangedScratcher, put: &mut dyn FnMut(&str, Value)) {
    for (name, n) in [
        ("hanged_scratcher.flags", st.flags as i64),
        ("hanged_scratcher.timer", st.timer as i64),
        ("hanged_scratcher.target_heading", st.target_heading as i64),
        ("hanged_scratcher.shape_from", st.shape_from as i64),
        ("hanged_scratcher.step_x", st.step_x as i64),
        ("hanged_scratcher.step_z", st.step_z as i64),
        ("hanged_scratcher.home_x", st.home_x as i64),
        ("hanged_scratcher.home_z", st.home_z as i64),
        ("hanged_scratcher.last_heading", st.last_heading as i64),
        ("hanged_scratcher.cry_timer", st.cry_timer as i64),
        ("hanged_scratcher.step_2", st.step_2 as i64),
        ("hanged_scratcher.step_1", st.step_1 as i64),
        ("hanged_scratcher.signal", st.signal as i64),
        ("hanged_scratcher.call_timer", st.call_timer as i64),
        ("hanged_scratcher.run_speed", st.run_speed as i64),
        ("hanged_scratcher.walk_speed", st.walk_speed as i64),
    ] {
        put(name, Value::Int(n));
    }
}

/// What they share, on the named line (`hanged_scratchers.<value>`).
pub(super) fn named_shared(shared: &Shared, put: &mut dyn FnMut(String, Value)) {
    put("hanged_scratchers.fall_anim_speed".into(), Value::Int(shared.fall_anim_speed as i64));
}

// ---- Its states, animations and flags ----------------------------------------------------------------------------------

/// Its control states: none (to be set up); hanging, waiting for Harry; hanging still; crawling along the ceiling;
/// striking down from it; standing unseen until it is on screen; standing about; walking toward Harry; falling from the
/// ceiling; hit hanging or crawling, hit standing; dropping wounded; wounded on the floor; dying; its scripted entrance;
/// the swipe at Harry; waiting for a signal no code gives (no spawn of the game's sets it).
const NONE: u8 = 0;
const HANG: u8 = 1;
const HANG_STILL: u8 = 2;
const CRAWL: u8 = 3;
const STRIKE: u8 = 4;
const LIE_IN_WAIT: u8 = 5;
const IDLE: u8 = 6;
const WALK_TO_HARRY: u8 = 7;
const FALL: u8 = 8;
const HIT_HANGING: u8 = 9;
const HIT_STANDING: u8 = 10;
const DROP_WOUNDED: u8 = 11;
const WOUNDED: u8 = 12;
const DYING: u8 = 13;
const ENTER: u8 = 14;
const SWIPE: u8 = 15;
const WAIT_FOR_SIGNAL: u8 = 16;

/// Its animations by number: its strike and swipe (Harry's hit checks run while they play); its dying falls (from
/// lying dropped, from lying wounded); a hit while hanging; a recoil on the floor; the wounded drop; the collapse to
/// the floor; lying dropped, lying wounded; hanging, standing; the fall; crawling, walking; hit while lying dropped or
/// lying wounded; hit, standing, past its strength (into the collapse).
const A_STRIKE: i32 = 4;
const A_SWIPE: i32 = 5;
const A_DIE_DROPPED: i32 = 6;
const A_DIE_WOUNDED: i32 = 7;
const A_HIT_HANGING: i32 = 8;
const A_RECOIL: i32 = 9;
const A_DROP: i32 = 10;
const A_COLLAPSE: i32 = 11;
const A_LYING_DROPPED: i32 = 12;
const A_LYING_WOUNDED: i32 = 13;
const A_HANGING: i32 = 14;
const A_STANDING: i32 = 15;
const A_FALL: i32 = 16;
const A_CRAWL: i32 = 17;
const A_WALK: i32 = 18;
const A_HIT_LYING_DROPPED: i32 = 21;
const A_HIT_LYING_WOUNDED: i32 = 22;
const A_HIT_TO_COLLAPSE: i32 = 23;

/// Its flags: off the ground; it will fall (and while off the ground it collides as state 4); its blood has pooled;
/// hit this frame (its cry of pain follows); a cry is due; its entrance's landing has sounded; its entrance plays (set
/// by the place's script; else its first animations wait); its entrance's cry has sounded; its collision state is left
/// as it is.
const AIRBORNE: i16 = 1 << 0;
const WILL_FALL: i16 = 1 << 1;
const BLOOD_POOLED: i16 = 1 << 2;
const HIT: i16 = 1 << 4;
const CRY_DUE: i16 = 1 << 5;
const LANDED: i16 = 1 << 6;
const ENTRANCE_PLAYS: i16 = 1 << 7;
const ENTRANCE_CRIED: i16 = 1 << 8;
const COLLISION_LEFT: i16 = 1 << 9;

/// The group flags' bit while one of them swipes or strikes at Harry.
const SWIPING: u16 = 1 << 1;

/// The difficulties.
const EASY: i32 = -1;
const NORMAL: i32 = 0;
const HARD: i32 = 1;

/// Ground kinds: where a killing hit mostly misses (and the ceiling never ends); water.
const GROUND_SPARING: i32 = 7;
const WATER: i32 = 11;

/// Its attacks on Harry (attack kinds): the strike from the ceiling, the swipe on the floor.
const CEILING_STRIKE: i32 = 44;
const FLOOR_SWIPE: i32 = 45;

/// Its sounds: its entrance's cry, a step, a cry, its cry of pain, landing, a splash on water, a call it gives now and
/// then, a cry off the ground.
const SFX_ENTRANCE_CRY: i32 = 1577;
const SFX_STEP: i32 = 1578;
const SFX_CRY: i32 = 1579;
const SFX_PAIN: i32 = 1580;
const SFX_LANDING: i32 = 1581;
const SFX_SPLASH: i32 = 1582;
const SFX_CALL: i32 = 1583;
const SFX_AIRBORNE_CRY: i32 = 1584;

/// How loud its sounds play: its cries, landings and the walk's steps; a fall's landing; the crawl's steps.
const LOUD: i32 = 128;
const QUIET: i32 = 64;
const QUIETEST: i32 = 32;

/// What a heading search gives when no heading is clear.
const NO_HEADING: i16 = 4096;

/// The blood pooled under it as it dies: the pools table's animation, the blood's kind.
const POOLS: i32 = 8;
const BLOOD: i32 = 8;

// The first row of each stretch of its collision keyframes. The rows run on across these names (the game's code reads
// them as one table), so a stretch's last rows are also read as the next's first where its keyframes say so.

/// The strike; its last row.
const R_STRIKE: i32 = 0;
const R_STRIKE_END: i32 = 17;
/// Lying where it dropped.
const R_LYING_DROPPED: i32 = 18;
/// A hit while hanging; its last row.
const R_HIT_HANGING: i32 = 19;
const R_HIT_HANGING_END: i32 = 25;
/// The wounded drop; the row its fall ends on.
const R_DROP: i32 = 26;
const R_DROP_END: i32 = 38;
/// Hanging, crawling.
const R_HANGING: i32 = 39;
/// The fall from the ceiling; its last row.
const R_FALL: i32 = 40;
const R_FALL_END: i32 = 62;
/// Lying wounded.
const R_LYING_WOUNDED: i32 = 63;
/// A recoil on the floor; its last row.
const R_RECOIL: i32 = 64;
const R_RECOIL_END: i32 = 69;
/// The collapse to the floor; its last row.
const R_COLLAPSE: i32 = 70;
const R_COLLAPSE_END: i32 = 76;
/// Standing, walking.
const R_STANDING: i32 = 77;
/// Its entrances.
const R_ENTRANCE: i32 = 78;
/// The swipe; its 20 rows end the table (the last row of all: 98).
const R_SWIPE: i32 = 79;
const R_LAST: i32 = 98;

/// A stretch of a place's ground where the ceiling ends: its lowest and highest x and z (4096ths of a metre, both ends
/// included).
#[derive(Clone, Copy, Debug)]
struct NoCeiling {
    x: [i32; 2],
    z: [i32; 2],
}

/// `m` metres; a shade past it; a shade before it.
const fn at(m: i32) -> i32 {
    m * 4096
}
const fn past(m: i32) -> i32 {
    m * 4096 + 1
}
const fn before(m: i32) -> i32 {
    m * 4096 - 1
}

/// As far as the place's ground goes, either way.
const LOWEST: i32 = i32::MIN;
const HIGHEST: i32 = i32::MAX;

/// Where the ceiling ends in each place that holds its code (each place's own numbers).
const CEILING_ENDS: [(&str, &[NoCeiling]); 2] = [
    (
        "map5_s00",
        &[
            NoCeiling { x: [past(-40), HIGHEST], z: [past(-9), HIGHEST] },
            NoCeiling { x: [at(-62), at(-57)], z: [past(-10), HIGHEST] },
            NoCeiling { x: [at(-62), at(-57)], z: [LOWEST, before(-14)] },
            NoCeiling { x: [at(-89), at(-80)], z: [LOWEST, at(-89)] },
        ],
    ),
    (
        "map6_s03",
        &[
            NoCeiling { x: [LOWEST, -1], z: [LOWEST, before(38)] },
            NoCeiling { x: [LOWEST, before(-22)], z: [at(57), at(63)] },
            NoCeiling { x: [past(-18), -1], z: [at(57), at(63)] },
            NoCeiling { x: [0, before(18)], z: [at(57), at(63)] },
            NoCeiling { x: [past(22), HIGHEST], z: [at(57), at(63)] },
            NoCeiling { x: [0, before(18)], z: [at(17), at(23)] },
            NoCeiling { x: [past(22), HIGHEST], z: [at(17), at(23)] },
        ],
    ),
];

/// Whether the ceiling ends at (`x`, `z`) in place `place`.
fn ceiling_ends(place: &str, x: i32, z: i32) -> bool {
    let (_, stretches) =
        CEILING_ENDS.iter().find(|(p, _)| *p == place).unwrap_or_else(|| panic!("{place} holds no Hanged Scratchers' ceiling"));
    stretches.iter().any(|s| (s.x[0]..=s.x[1]).contains(&x) && (s.z[0]..=s.z[1]).contains(&z))
}

// ---- Small helpers -------------------------------------------------------------------------------------------------------

/// `a` times `b` (4.12), through 64 bits.
fn mul(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 12) as i32
}

/// Its anim table among the running place's.
fn table(w: &World) -> usize {
    npc::table_named(w, CHARACTER).unwrap_or_else(|| panic!("the running map {} has no Hanged Scratcher's anim table", w.map.name))
}

/// The duration its anim table's entry for `status` holds.
fn duration_of(w: &World, status: u8) -> i32 {
    match w.chars.map_anims[table(w)][status as usize].duration {
        Duration::Constant(d) => d,
        Duration::Variable => 0,
    }
}

/// Its distance to Harry on the ground plane.
fn distance_to_harry(w: &World, who: usize) -> i32 {
    let c = &w.chars.list[who];
    length_xz(w.harry.position[0].wrapping_sub(c.position[0]), w.harry.position[2].wrapping_sub(c.position[2]))
}

/// The heading toward Harry.
fn heading_to_harry(w: &World, who: usize) -> i32 {
    let c = &w.chars.list[who];
    maths::atan2(w.harry.position[0].wrapping_sub(c.position[0]), w.harry.position[2].wrapping_sub(c.position[2]))
}

/// How far it has to turn to face Harry, -180 to 180 degrees.
fn turn_to_harry(w: &World, who: usize) -> i16 {
    wrap_signed(heading_to_harry(w, who).wrapping_sub(w.chars.list[who].rotation[1] as i32)) as i16
}

/// The kind of the ground at (`x`, `z`).
fn ground_kind(w: &mut World, x: i32, z: i32) -> i32 {
    with_space(w, |physics, space, _| physics.ground_at(space, x, z)).kind as i32
}

/// Whether a wall stands between it and Harry.
fn wall_between(w: &mut World, who: usize) -> bool {
    let harry = w.chars.list.len();
    with_space(w, |physics, space, _| physics.wall_between(space, who, harry))
}

/// Whether it sees Harry: where the flashlight is allowed, within `lit` (base range, range step) when the room is lit,
/// within `dark` when it is dark.
fn sees_harry_in_light(w: &mut World, who: usize, lit: (i32, i32), dark: (i32, i32)) -> bool {
    let flags = w.environment.current.preset.flags;
    let sees = |w: &mut World, (base, step): (i32, i32)| {
        with_space(w, |physics, space, _| physics.sees_harry(space, who, 1, base, step, flags as i32))
    };
    (flags & (DARK | FLASHLIGHT_ALLOWED) == FLASHLIGHT_ALLOWED && sees(w, lit))
        || (flags & FLASHLIGHT_ALLOWED != 0 && flags & DARK != 0 && sees(w, dark))
}

/// Starts it walking toward Harry.
fn start_walk(c: &mut Character) {
    c.control_state = WALK_TO_HARRY;
    c.anim.status = anim(A_WALK, false) as u8;
}

/// Starts it crawling along the ceiling.
fn start_crawl(c: &mut Character) {
    c.control_state = CRAWL;
    c.anim.status = anim(A_CRAWL, false) as u8;
}

/// A heading turned one step (`step`) to the side of `turn`.
fn turn_by(heading: i16, turn: i16, step: i32) -> i16 {
    if turn > 0 { heading.wrapping_add(step as i16) } else { heading.wrapping_sub(step as i16) }
}

/// No damage and no push left for the frame.
fn clear_damage(c: &mut Character) {
    c.damage = 0;
    c.push = [0; 3];
}

/// Plays a landing at `at` (a splash on water).
fn play_landing(w: &mut World, s: &mut Services<'_>, at: [i32; 3], loudness: i32) {
    let sound = if ground_kind(w, at[0], at[2]) == WATER { SFX_SPLASH } else { SFX_LANDING };
    requests::play_at(w, s, sound, at, loudness, 0);
}

// ---- Its frame -----------------------------------------------------------------------------------------------------------

/// A Hanged Scratcher's frame (hanged_scratcher.rs:301-313): set up when new, the frame's hits taken, its control state
/// run, moved, its animation played, its collision shape set, its sounds played.
pub fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.list[who].control_state == NONE {
        init(w, who);
    }
    take_damage(w, who);
    control(w, s, who);
    move_step(w, s, who);
    animate(w, who);
    update_shape(w, who);
    play_sounds(w, s, who);
}

/// The place's script starts the entrance of the Hanged Scratcher `c` (the sewer's key cutscene: without it the
/// entrance's first animations wait on their first keyframe).
#[allow(dead_code)]
pub fn start_entrance(c: &mut Character) {
    st_mut(c).raise(ENTRANCE_PLAYS);
}

/// Set up by its spawn's state step (hanged_scratcher.rs:321-393): 350 health (hard: 1.35 times as much), still; 3 and
/// 9 hanging 3.6 metres up, upside down (3 hanging still); standing unseen (7, 14) or about (6, 17; 17 waits 1.2 seconds
/// first); its entrance (18 from a wall, 19 from water, 20 from the ceiling). Its run and walk speeds: easy 2.7 and 2.4,
/// normal 3.0 and 2.8, hard 3.8 and 3.6 metres a second, each less a random part of a quarter.
fn init(w: &mut World, who: usize) {
    let difficulty = w.save.difficulty;
    let c = &mut w.chars.list[who];
    *st_mut(c) = HangedScratcher::default();
    c.health = q12(350.0);
    if difficulty == HARD {
        c.health = mul(c.health, q12(1.35));
    }
    c.move_speed = 0;
    c.fall_speed = 0;
    c.heading = c.rotation[1];
    c.rotation[0] = 0;
    clear_damage(c);
    let on_floor = |c: &mut Character, state: u8| {
        c.control_state = state;
        set_animation(c, anim(A_STANDING, true), 232);
        c.position[1] = 0;
        c.rotation[2] = 0;
    };
    match c.state_step {
        step @ (3 | 9) => {
            c.control_state = if step == 3 { HANG_STILL } else { HANG };
            set_animation(c, anim(A_HANGING, true), 222);
            c.position[1] = q12(-3.6);
            c.rotation[2] = deg(180.0) as i16;
        }
        7 | 14 => on_floor(c, LIE_IN_WAIT),
        step @ (6 | 17) => {
            if step == 17 {
                st_mut(c).timer = q12(1.2) as u16;
            }
            on_floor(c, IDLE);
        }
        step @ 18..=20 => {
            c.control_state = ENTER;
            c.position[1] = 0;
            c.rotation[2] = 0;
            // From a wall (animation 1), from water (2), from the ceiling (3).
            let (entrance, keyframe) = match step {
                18 => (1, 0),
                19 => (2, 51),
                _ => (3, 87),
            };
            set_animation(c, anim(entrance, true), keyframe);
        }
        _ => {}
    }
    st_mut(c).home_x = c.position[0];
    st_mut(c).home_z = c.position[2];
    let (run, walk) = match difficulty {
        EASY => (q12(2.7), q12(2.4)),
        NORMAL => (q12(3.0), q12(2.8)),
        _ => (q12(3.8), q12(3.6)),
    };
    let run_speed = (w.random.next_15_bits() % (run >> 2) + (run.wrapping_mul(3) >> 2)) as u16;
    let walk_speed = (w.random.next_15_bits() % (walk >> 2) + (walk.wrapping_mul(3) >> 2)) as u16;
    let c = &mut w.chars.list[who];
    st_mut(c).run_speed = run_speed;
    st_mut(c).walk_speed = walk_speed;
    c.flags |= NO_RADIO_STATIC | combat::REELING;
}

/// The frame's hits (hanged_scratcher.rs:400-471): its health drops by the damage; the push (plus a quarter of its own
/// move) becomes its move at a quarter of its length a second, along the push. Hanging or crawling, it is knocked down
/// (over sparing ground a killing hit leaves it 1 health and misses three times in four; away from Harry, off that
/// ground, it may fall, one in four). On the floor it recoils, or at 100 health or less collapses. Falling, the push's
/// height adds to its fall. A strike or swipe a hit ends frees the group's. Every hit restarts its timer and marks it
/// hit.
fn take_damage(w: &mut World, who: usize) {
    let data = w.data.clone();
    let harry = w.harry.position;
    let c = &mut w.chars.list[who];
    if c.damage > 0 && c.health > 0 {
        c.health = c.health.wrapping_sub(c.damage).max(0);
        // 4.12 times 4.12, shifted by 14: a quarter of its move.
        c.push[0] = c.push[0].wrapping_add(c.move_speed.wrapping_mul(maths::sin(&data, c.heading as i32)) >> 14);
        c.push[2] = c.push[2].wrapping_add(c.move_speed.wrapping_mul(maths::cos(&data, c.heading as i32)) >> 14);
        let (last_speed, last_heading) = (c.move_speed, c.heading);
        c.move_speed = length_xz(c.push[0], c.push[2]).wrapping_shl(12) / q12(4.0);
        c.heading = maths::atan2(c.push[0], c.push[2]) as i16;
        let state = c.control_state;
        let status = c.anim.status as i32;
        let [x, _, z] = c.position;
        match state {
            HANG | HANG_STILL | CRAWL | STRIKE | HIT_HANGING => {
                if state == STRIKE {
                    *enemy::group_flags(w) &= !SWIPING;
                }
                let ground = ground_kind(w, x, z);
                if w.chars.list[who].health == 0 && ground == GROUND_SPARING {
                    w.chars.list[who].health = 1;
                    if roll(w, 16) < 12 {
                        let c = &mut w.chars.list[who];
                        (c.move_speed, c.heading) = (last_speed, last_heading);
                        clear_damage(c);
                        return;
                    }
                }
                let (away_x, away_z) = (x.wrapping_sub(harry[0]).wrapping_abs(), z.wrapping_sub(harry[2]).wrapping_abs());
                if away_x > q12(0.2) && away_z > q12(0.2) && ground != GROUND_SPARING && w.random.next_15_bits() & 0xF < 4 {
                    st_mut(&mut w.chars.list[who]).raise(WILL_FALL);
                }
                let c = &mut w.chars.list[who];
                c.control_state = HIT_HANGING;
                c.anim.status = anim(A_HIT_HANGING, false) as u8;
            }
            SWIPE | LIE_IN_WAIT | IDLE | WALK_TO_HARRY | HIT_STANDING => {
                if state == SWIPE {
                    *enemy::group_flags(w) &= !SWIPING;
                }
                let c = &mut w.chars.list[who];
                if c.health > q12(100.0) {
                    c.control_state = HIT_STANDING;
                    c.anim.status = anim(A_RECOIL, false) as u8;
                } else {
                    c.control_state = WOUNDED;
                    c.anim.status = anim(A_HIT_TO_COLLAPSE, false) as u8;
                }
            }
            DROP_WOUNDED | FALL => {
                if state == DROP_WOUNDED && status == anim(A_LYING_DROPPED, true) {
                    c.anim.status = anim(A_HIT_LYING_DROPPED, false) as u8;
                }
                let fall = c.push[1].wrapping_shl(12) / q12(4.0);
                c.fall_speed = c.fall_speed.wrapping_add(fall);
            }
            WOUNDED if status == anim(A_LYING_WOUNDED, true) => c.anim.status = anim(A_HIT_LYING_WOUNDED, false) as u8,
            _ => {}
        }
        let c = &mut w.chars.list[who];
        st_mut(c).timer = 0;
        st_mut(c).raise(HIT);
    }
    clear_damage(&mut w.chars.list[who]);
}

/// Its control state run; Harry's hit checks stop unless its strike or swipe plays (hanged_scratcher.rs:477-503).
fn control(w: &mut World, s: &mut Services<'_>, who: usize) {
    let c = &mut w.chars.list[who];
    let status = c.anim.status as i32;
    if status != anim(A_STRIKE, true) && status != anim(A_SWIPE, true) {
        c.attack.phase = combat::NO_ATTACK;
    }
    match c.control_state {
        HANG => hang(w, who),
        HANG_STILL => hang_still(w, who),
        CRAWL => crawl(w, who),
        STRIKE => strike(w, who),
        LIE_IN_WAIT => lie_in_wait(w, who),
        IDLE => idle(w, who),
        WALK_TO_HARRY => walk_to_harry(w, who),
        FALL => fall(w, who),
        HIT_HANGING => hit_hanging(w, who),
        HIT_STANDING => hit_standing(w, who),
        DROP_WOUNDED => drop_wounded(w, who),
        WOUNDED => wounded(w, who),
        DYING => die(w, who),
        ENTER => enter(w, s, who),
        SWIPE => swipe(w, who),
        WAIT_FOR_SIGNAL => wait_for_signal(w, who),
        _ => {}
    }
}

/// Hanging (control state 1; hanged_scratcher.rs:508-518): with Harry within a metre, no wall between them and in its
/// sight (lit: 2 metres plus 1.5 ahead; dark: 1.5 plus 0.3), it crawls at him.
fn hang(w: &mut World, who: usize) {
    if distance_to_harry(w, who) < q12(1.0)
        && !wall_between(w, who)
        && sees_harry_in_light(w, who, (q12(2.0), q12(1.5)), (q12(1.5), q12(0.3)))
    {
        start_crawl(&mut w.chars.list[who]);
    }
}

/// Standing unseen (control state 5; hanged_scratcher.rs:524-542): once it is on screen (a box a metre wide and a metre
/// tall over its feet) or Harry is within a metre, with no wall between them, it walks toward him when it sees him
/// (lit: 1.5 metres plus 0.5 ahead; dark: 1.2 plus 0.3).
fn lie_in_wait(w: &mut World, who: usize) {
    let [x, y, z] = w.chars.list[who].position;
    // The lower and higher of `a - below` and `a + above`.
    let span = |a: i32, below: i32, above: i32| {
        let (low, high) = (a.wrapping_sub(below), a.wrapping_add(above));
        (low.min(high), low.max(high))
    };
    let (x0, x1) = span(x, q12(0.5), q12(0.5));
    let (y0, y1) = span(y, q12(1.0), 0);
    let (z0, z1) = span(z, q12(0.5), q12(0.5));
    if (box_on_screen(&w.view, x0, x1, y0, y1, z0, z1) || distance_to_harry(w, who) < q12(1.0))
        && !wall_between(w, who)
        && sees_harry_in_light(w, who, (q12(1.5), q12(0.5)), (q12(1.2), q12(0.3)))
    {
        start_walk(&mut w.chars.list[who]);
    }
}

/// Standing about (control state 6; hanged_scratcher.rs:548-564): it slows to a stop; standing, once its timer has run
/// out, it starts toward Harry one time in 128 within 12 metres, else one in 16 within 6. Its timer runs down.
fn idle(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let distance = distance_to_harry(w, who);
    approach(&mut w.chars.list[who], delta_time, q12(4.0), 0);
    let c = &w.chars.list[who];
    if st(c).timer == 0
        && c.anim.status as i32 == anim(A_STANDING, true)
        && ((distance < q12(12.0) && roll(w, 128) == 0) || (distance < q12(6.0) && roll(w, 16) == 0))
    {
        start_walk(&mut w.chars.list[who]);
    }
    let c = &mut w.chars.list[who];
    st_mut(c).timer = (st(c).timer as i32 - delta_time).max(0) as u16;
}

/// Walking toward Harry (control state 7; hanged_scratcher.rs:573-644): over 16 metres away it stops. Facing him with no
/// wall between them it walks at its walk speed; else it walks on (half its speed turned over 45 degrees within 4
/// metres, slowing to a stop turned over 90 or close) and every 0.6 seconds (0.3, one time in 8, with a wall between
/// them) picks a heading toward him along which it sees a metre ahead (turning back when none), and within 2 metres in
/// sight heads straight at him; it turns at 90 degrees a second. Within 1.2 metres, facing him within 20 degrees with no
/// wall between them, Harry alive and not frozen and none of its group swiping, it swipes at him.
fn walk_to_harry(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let [hx, _, hz] = w.harry.position;
    let distance = distance_to_harry(w, who);
    let turn = (turn_to_harry(w, who) as i32).abs();
    let heading_to = heading_to_harry(w, who);
    if distance > q12(16.0) {
        let c = &mut w.chars.list[who];
        c.control_state = IDLE;
        st_mut(c).timer = q12(0.5) as u16;
        c.anim.status = anim(A_STANDING, false) as u8;
        st_mut(c).shape_from = 37;
        return;
    }
    let blocked = wall_between(w, who);
    // An eighth of the frame's time, plus 1.
    let close_enough = (delta_time >> 3) + 1;
    let walk = st(&w.chars.list[who]).walk_speed as i32;
    if turn < close_enough && !blocked {
        let c = &mut w.chars.list[who];
        approach(c, delta_time, q12(2.0), walk);
        st_mut(c).timer = 0;
    } else {
        let c = &mut w.chars.list[who];
        if blocked || (turn < deg(45.0) && distance > q12(2.0)) {
            approach(c, delta_time, q12(2.0), walk);
        } else if turn < deg(90.0) && distance > q12(4.0) {
            approach(c, delta_time, q12(2.0), walk / 2);
        } else {
            approach(c, delta_time, q12(4.0), 0);
        }
        st_mut(c).timer = st(c).timer.wrapping_add(delta_time as u16);
        let timer = st(c).timer as i32;
        if distance < q12(2.0) && !blocked {
            st_mut(c).timer = 0;
            st_mut(c).target_heading = heading_to as i16;
        } else if timer > q12(0.6) || (timer > q12(0.3) && blocked && roll(w, 8) == 0) {
            let heading = with_space(w, |physics, space, random| physics.clear_heading(space, random, who, q12(1.0), hx, hz, 4096, true)) as i16;
            let c = &mut w.chars.list[who];
            st_mut(c).timer = 0;
            st_mut(c).target_heading = if heading == NO_HEADING { c.rotation[1].wrapping_sub(2048) } else { heading };
        }
        let c = &mut w.chars.list[who];
        let target = st(c).target_heading;
        let left = wrap_signed(target.wrapping_sub(c.rotation[1]) as i32) as i16;
        c.rotation[1] =
            if (left as i32).abs() > close_enough { turn_by(c.rotation[1], left, this_frame(delta_time, deg(90.0))) } else { target };
    }
    if !blocked
        && *enemy::group_flags(w) & SWIPING == 0
        && !w.harry.frozen
        && w.harry.health > 0
        && distance_to_harry(w, who) < q12(1.2)
        && (turn_to_harry(w, who) as i32).abs() < deg(20.0)
    {
        *enemy::group_flags(w) |= SWIPING;
        let c = &mut w.chars.list[who];
        c.control_state = SWIPE;
        st_mut(c).timer = 0;
        c.anim.status = anim(A_SWIPE, false) as u8;
    }
}

/// Its entrance (control state 14; hanged_scratcher.rs:650-693): its first animations play at 9.6 keyframes a second once
/// the script starts it (else they wait); it is hidden at keyframe 51 (under water); its landings sound once at keyframes
/// 42-44 (where it is), 84-86 (0.6 metres ahead) and 94-96 (a metre behind), and it cries at 52-54.
fn enter(w: &mut World, s: &mut Services<'_>, who: usize) {
    let t = table(w);
    let c = &w.chars.list[who];
    let status = c.anim.status;
    let duration = if st(c).has(ENTRANCE_PLAYS) && (status as i32) < anim(A_STRIKE, false) { q12(9.6) } else { 0 };
    w.chars.map_anims[t][status as usize].duration = Duration::Constant(duration);
    let c = &mut w.chars.list[who];
    let keyframe = c.anim.time >> 12;
    c.anim.visible = keyframe != 51;
    let [x, y, z] = c.position;
    if !st(c).has(LANDED) {
        for (keyframes, at) in [(42..=44, z), (84..=86, z.wrapping_add(q12(0.6))), (94..=96, z.wrapping_sub(q12(1.0)))] {
            if keyframes.contains(&keyframe) {
                st_mut(&mut w.chars.list[who]).raise(LANDED);
                play_landing(w, s, [x, y, at], LOUD);
            }
        }
    }
    let c = &mut w.chars.list[who];
    if !st(c).has(ENTRANCE_CRIED) && (52..=54).contains(&keyframe) {
        st_mut(c).raise(ENTRANCE_CRIED);
        requests::play_at(w, s, SFX_ENTRANCE_CRY, [x, y.wrapping_add(q12(0.5)), z.wrapping_add(q12(1.5))], LOUD, 0);
    }
}

/// Hanging still (control state 2; hanged_scratcher.rs:698-706): it slows to a stop; with Harry within 5 metres (or
/// within 20, one time in 32768) it crawls toward him.
fn hang_still(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let distance = distance_to_harry(w, who);
    approach(&mut w.chars.list[who], delta_time, q12(4.0), 0);
    if distance < q12(5.0) || (distance < q12(20.0) && w.random.next_15_bits() == 0) {
        start_crawl(&mut w.chars.list[who]);
    }
}

/// Crawling along the ceiling toward Harry (control state 3; hanged_scratcher.rs:716-786). Facing him it runs at its run
/// speed; else it runs on (half its speed turned over 60 degrees within 4 metres, slowing to a stop turned over 120 or
/// close) turning toward him at 180 degrees a second. Where the ceiling ends it falls. Right above Harry (3.5 to 3.7
/// metres up, within a metre, facing him within 30 degrees), Harry alive and not frozen and none of its group swiping,
/// it strikes down at him; over 20 metres away it hangs still again (1 in 32 frames).
fn crawl(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let [hx, hy, hz] = w.harry.position;
    let distance = distance_to_harry(w, who);
    let turn = (turn_to_harry(w, who) as i32).abs() as i16 as i32;
    let heading_to = heading_to_harry(w, who);
    // A quarter of the frame's time, plus 1.
    let close_enough = (delta_time >> 2) + 1;
    let c = &mut w.chars.list[who];
    let run = st(c).run_speed as i32;
    if turn < close_enough {
        approach(c, delta_time, q12(4.0), run);
        st_mut(c).timer = 0;
    } else {
        if turn < deg(60.0) && distance > q12(2.0) {
            approach(c, delta_time, q12(4.0), run);
        } else if turn < deg(120.0) && distance > q12(4.0) {
            approach(c, delta_time, q12(4.0), run / 2);
        } else {
            approach(c, delta_time, q12(4.0), 0);
        }
        st_mut(c).timer = st(c).timer.wrapping_add(delta_time as u16);
        let timer = st(c).timer as i32;
        let reach = if distance > q12(7.5) && timer > q12(1.8) {
            Some(q12(5.0))
        } else if distance > q12(3.0) && timer > q12(0.6) {
            Some(q12(1.5))
        } else {
            None
        };
        if let Some(reach) = reach {
            let heading = with_space(w, |physics, space, random| physics.clear_heading(space, random, who, reach, hx, hz, 4096, true)) as i16;
            let c = &mut w.chars.list[who];
            st_mut(c).target_heading = if heading == NO_HEADING { c.rotation[1] } else { heading };
        } else {
            st_mut(c).target_heading = heading_to as i16;
        }
        let c = &mut w.chars.list[who];
        st_mut(c).timer = 0;
        let left = wrap_signed(st(c).target_heading.wrapping_sub(c.rotation[1]) as i32) as i16;
        if (left as i32).abs() > close_enough {
            c.rotation[1] = turn_by(c.rotation[1], left, this_frame(delta_time, q12(0.5)));
        }
    }
    if no_ceiling(w, who) {
        let c = &mut w.chars.list[who];
        c.control_state = FALL;
        c.anim.status = anim(A_FALL, false) as u8;
        c.move_speed = 0;
        st_mut(c).raise(WILL_FALL);
        return;
    }
    if !w.harry.frozen && *enemy::group_flags(w) & SWIPING == 0 && w.harry.health > 0 && distance < q12(1.0) && turn < deg(30.0) {
        let below = w.chars.list[who].position[1].wrapping_sub(hy);
        if below < q12(-3.5) && below > q12(-3.7) {
            *enemy::group_flags(w) |= SWIPING;
            let c = &mut w.chars.list[who];
            c.control_state = STRIKE;
            st_mut(c).timer = 0;
            c.anim.status = anim(A_STRIKE, false) as u8;
            return;
        }
    }
    if distance > q12(20.0) && roll(w, 32) == 0 {
        let c = &mut w.chars.list[who];
        c.control_state = HANG_STILL;
        c.anim.status = anim(A_HANGING, false) as u8;
    }
}

/// Striking down at Harry from the ceiling (control state 4; hanged_scratcher.rs:792-838): at keyframes 98-103 it turns
/// toward him at 180 degrees a second and edges at him (a metre a second, beyond 0.2 metres), its hit checks running; at
/// 104-105 it strikes from 1.45 metres up (toward Harry's middle, a cry due); hanging again it crawls on (over 6 metres
/// away, 1 in 16 frames) or after 3 seconds hangs still (1 in 8 frames), letting its group swipe again.
fn strike(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let distance = distance_to_harry(w, who);
    let turn = turn_to_harry(w, who);
    let c = &mut w.chars.list[who];
    let keyframe = c.anim.time >> 12;
    if (98..=103).contains(&keyframe) {
        if (turn as i32).abs() as i16 as i32 > (delta_time >> 2) + 1 {
            c.rotation[1] = turn_by(c.rotation[1], turn, this_frame(delta_time, q12(0.5)));
        }
        c.move_speed = if distance > q12(0.2) { q12(1.0) } else { 0 };
        c.attack.phase = combat::STARTED;
    } else {
        c.move_speed = 0;
        let status = c.anim.status as i32;
        if (104..=105).contains(&keyframe) {
            let from = [c.position[0], q12(-1.45), c.position[2]];
            let heading = c.rotation[1];
            st_mut(c).raise(CRY_DUE);
            let middle = w.harry.position[1].wrapping_add(w.harry.shape.eyes as i32).wrapping_sub(from[1]);
            let tilt = maths::atan2(distance, middle) as i16;
            let t = table(w);
            combat::start_attack(w, who, t, 1, CEILING_STRIKE, from, heading, tilt);
        } else if status >> 1 == A_HANGING {
            if distance > q12(6.0) && roll(w, 16) == 0 {
                let c = &mut w.chars.list[who];
                start_crawl(c);
                st_mut(c).timer = 0;
                *enemy::group_flags(w) &= !SWIPING;
            } else {
                let c = &mut w.chars.list[who];
                st_mut(c).timer = st(c).timer.wrapping_add(delta_time as u16);
                if st(c).timer as i32 > q12(3.0) && roll(w, 8) == 0 {
                    let c = &mut w.chars.list[who];
                    st_mut(c).timer = 0;
                    c.control_state = HANG_STILL;
                    *enemy::group_flags(w) &= !SWIPING;
                }
            }
        }
    }
}

/// Falling from the ceiling (control state 8; hanged_scratcher.rs:845-868): in the air it falls at half gravity, its fall
/// animation at 15 keyframes a second, stopping at keyframe 259; on the ground the animation plays at 12; at keyframes
/// 245-256 it rolls upright (45 a frame at 60 frames a second). Standing, it stands about, or at 100 health or less
/// crawls off wounded.
fn fall(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let gravity = w.clock.gravity;
    let c = &mut w.chars.list[who];
    let keyframe = c.anim.time >> 12;
    let pace = if st(c).has(AIRBORNE) {
        c.fall_speed = c.fall_speed.wrapping_add(gravity >> 1);
        if keyframe == 259 { 0 } else { q12(15.0) }
    } else {
        q12(12.0)
    };
    if (245..=256).contains(&keyframe) {
        c.rotation[2] = (c.rotation[2] as i32 - 45 * delta_time / 68).max(0) as i16;
    }
    if c.anim.status as i32 >> 1 == A_STANDING {
        c.move_speed = 0;
        if c.health > q12(100.0) {
            c.control_state = IDLE;
            st_mut(c).timer = q12(0.5) as u16;
        } else {
            c.control_state = WOUNDED;
            c.anim.status = anim(A_COLLAPSE, false) as u8;
            st_mut(c).shape_from = 31;
        }
    }
    w.chars.hanged_scratchers.fall_anim_speed = pace;
}

/// Hit while hanging or crawling (control state 9; hanged_scratcher.rs:874-892): it slows to a stop; then, hanging, still
/// strong (over 100 health) or over sparing ground, it falls (if it will) or crawls on (1 in 8 frames); weaker, it drops
/// wounded.
fn hit_hanging(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    approach(c, delta_time, q12(4.0), 0);
    if c.anim.status as i32 >> 1 == A_HANGING && c.move_speed == 0 {
        let [x, _, z] = c.position;
        let ground = ground_kind(w, x, z);
        let c = &mut w.chars.list[who];
        if c.health > q12(100.0) || ground == GROUND_SPARING {
            if st(c).has(WILL_FALL) {
                c.control_state = FALL;
                c.anim.status = anim(A_FALL, false) as u8;
            } else if roll(w, 8) == 0 {
                start_crawl(&mut w.chars.list[who]);
            }
        } else {
            c.control_state = DROP_WOUNDED;
            c.anim.status = anim(A_DROP, false) as u8;
        }
    }
}

/// Hit on the floor (control state 10; hanged_scratcher.rs:898-908): it slows to a stop; standing still it walks at Harry
/// again (1 in 8 frames).
fn hit_standing(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    approach(c, delta_time, q12(4.0), 0);
    if c.anim.status as i32 >> 1 == A_STANDING && c.move_speed == 0 && roll(w, 8) == 0 {
        start_walk(&mut w.chars.list[who]);
    }
}

/// Dropping wounded from the ceiling (control state 11; hanged_scratcher.rs:915-946): in the air it falls at half gravity,
/// its fall animation at 10 keyframes a second over keyframes 176-184, else held; landed, it slows to a stop and its fall
/// skips to keyframe 186, played at 8. At keyframes 191-193 it lies on the floor (animation 12 from keyframe 202, rolled
/// upright); lying there it is taken as fallen, and with no health left it dies.
fn drop_wounded(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let gravity = w.clock.gravity;
    let c = &mut w.chars.list[who];
    let mut keyframe = c.anim.time >> 12;
    if st(c).has(AIRBORNE) {
        c.fall_speed = c.fall_speed.wrapping_add(gravity >> 1);
        w.chars.hanged_scratchers.fall_anim_speed = if (176..=184).contains(&keyframe) { q12(10.0) } else { 0 };
    } else {
        approach(c, delta_time, q12(4.0), 0);
        if c.anim.status as i32 >> 1 == A_DROP {
            if (176..=185).contains(&keyframe) {
                c.anim.time = q12(186.0);
                c.anim.keyframe = 186;
                keyframe = 186;
            }
            w.chars.hanged_scratchers.fall_anim_speed = q12(8.0);
        }
    }
    let c = &mut w.chars.list[who];
    if (191..=193).contains(&keyframe) {
        set_animation(c, anim(A_LYING_DROPPED, true), 202);
        c.rotation[2] = 0;
        return;
    }
    if c.anim.status as i32 == anim(A_LYING_DROPPED, true) {
        c.flags |= combat::FALLEN;
        if c.health <= 0 {
            c.control_state = DYING;
            c.anim.status = anim(A_DIE_DROPPED, false) as u8;
        }
    }
}

/// Wounded on the floor (control state 12; hanged_scratcher.rs:951-969): it slows to a stop, and at keyframes 192-199
/// drags itself forward (a tenth of its animation's pace); lying wounded it is taken as fallen, and with no health left
/// it dies.
fn wounded(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let data = w.data.clone();
    let duration = duration_of(w, w.chars.list[who].anim.status);
    let c = &mut w.chars.list[who];
    approach(c, delta_time, q12(4.0), 0);
    if (192..=199).contains(&(c.anim.time >> 12)) {
        let pace = mul(duration, delta_time).wrapping_mul(q12(0.7)) / q12(7.0);
        let heading = c.rotation[1] as i32;
        let (dx, dz) = (pace.wrapping_mul(maths::sin(&data, heading)) >> 12, pace.wrapping_mul(maths::cos(&data, heading)) >> 12);
        let st = st_mut(c);
        st.step_x = (st.step_x as i32).wrapping_add(dx) as i16;
        st.step_z = (st.step_z as i32).wrapping_add(dz) as i16;
    }
    if c.anim.status as i32 == anim(A_LYING_WOUNDED, true) {
        c.flags |= combat::FALLEN;
        if c.health <= 0 {
            c.control_state = DYING;
            c.anim.status = anim(A_DIE_WOUNDED, false) as u8;
        }
    }
}

/// Dying (control state 13; hanged_scratcher.rs:975-992): it slows to a stop; dead and not Harry's target, it is done
/// (health -1, not fallen, no collision, its collision state left as it is); stopped on the ground its blood pools under
/// it once and the save marks it killed.
fn die(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let target = w.harry.target;
    let c = &mut w.chars.list[who];
    approach(c, delta_time, q12(4.0), 0);
    if c.health == 0 && target != Some(c.id) {
        c.health = -1;
        c.flags &= !combat::FALLEN;
        c.shape.state = STATE_IGNORE;
        st_mut(c).raise(COLLISION_LEFT);
    }
    if c.move_speed == 0 && !st(c).has(AIRBORNE | BLOOD_POOLED) {
        blood::pools_under(w, who, POOLS, BLOOD);
        st_mut(&mut w.chars.list[who]).raise(BLOOD_POOLED);
        mark_enemy_killed(w, who);
    }
}

/// Swiping at Harry (control state 15; hanged_scratcher.rs:999-1036): at keyframes 116-123 it steps at him (a metre a
/// second, beyond a metre with its turn to him under 20 degrees); at 116-128 it turns to him at 45 degrees a second; at
/// 124-130 its swipe hits (from 0.8 metres up, a cry due). Standing after it, it lets its group swipe again and walks at
/// Harry after 2.5 seconds (or after 0.8, 1 in 32 frames).
fn swipe(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let distance = distance_to_harry(w, who);
    let turn = turn_to_harry(w, who);
    let heading_to = heading_to_harry(w, who) as i16;
    let c = &mut w.chars.list[who];
    let keyframe = c.anim.time >> 12;
    c.move_speed = if (116..=123).contains(&keyframe) && distance > q12(1.0) && (turn as i32).wrapping_abs() < deg(20.0) { q12(1.0) } else { 0 };
    if (116..=128).contains(&keyframe) {
        if (turn as i32).abs() > (delta_time >> 4) + 1 {
            c.rotation[1] = turn_by(c.rotation[1], turn, this_frame(delta_time, q12(0.125)));
        } else {
            c.rotation[1] = heading_to;
        }
    }
    if (124..=130).contains(&keyframe) {
        if c.attack.phase == combat::NO_ATTACK {
            c.attack.phase = combat::STARTED;
        }
        let from = [c.position[0], c.position[1].wrapping_sub(q12(0.8)), c.position[2]];
        let heading = c.rotation[1];
        st_mut(c).raise(CRY_DUE);
        let t = table(w);
        combat::start_attack(w, who, t, 1, FLOOR_SWIPE, from, heading, deg(90.0) as i16);
    }
    let c = &mut w.chars.list[who];
    if c.anim.status as i32 == anim(A_STANDING, true) {
        if st(c).timer == 0 {
            *enemy::group_flags(w) &= !SWIPING;
        }
        let c = &mut w.chars.list[who];
        st_mut(c).timer = st(c).timer.wrapping_add(delta_time as u16);
        let timer = st(c).timer as i32;
        if timer > q12(2.5) || (timer > q12(0.8) && roll(w, 32) == 0) {
            start_walk(&mut w.chars.list[who]);
        }
    } else {
        st_mut(c).timer = 0;
    }
}

/// Waiting for a signal (control state 16; hanged_scratcher.rs:1412-1417): once its signal word is set, it walks toward
/// Harry. No spawn of the game's sets this state.
fn wait_for_signal(w: &mut World, who: usize) {
    let c = &mut w.chars.list[who];
    if st(c).signal != 0 {
        start_walk(c);
    }
}

/// Whether the ceiling ends where it is, so that it falls crawling there (hanged_scratcher.rs:1043-1076): never over
/// sparing ground; else by the running place's stretches (`CEILING_ENDS`).
fn no_ceiling(w: &mut World, who: usize) -> bool {
    let [x, _, z] = w.chars.list[who].position;
    ground_kind(w, x, z) != GROUND_SPARING && ceiling_ends(&w.map.name, x, z)
}

/// Its move for the frame (hanged_scratcher.rs:1083-1109): its heading is where it faces; it falls in the floor states;
/// it moves with its own step; landing during the drop's and the fall's animations sounds (quieter in the fall).
fn move_step(w: &mut World, s: &mut Services<'_>, who: usize) {
    let gravity = w.clock.gravity;
    let c = &mut w.chars.list[who];
    c.rotation[1] = wrap_signed(c.rotation[1] as i32) as i16;
    c.heading = c.rotation[1];
    if matches!(c.control_state, LIE_IN_WAIT | IDLE | WALK_TO_HARRY | HIT_STANDING | WOUNDED | DYING) {
        c.fall_speed = c.fall_speed.wrapping_add(gravity);
    }
    let (dx, dz) = (st(c).step_x, st(c).step_z);
    let ground = move_character(w, who, dx, dz);
    let c = &mut w.chars.list[who];
    st_mut(c).step_z = 0;
    st_mut(c).step_x = 0;
    let was_airborne = st(c).has(AIRBORNE);
    if c.position[1] == ground {
        st_mut(c).lower(AIRBORNE);
        if was_airborne {
            let status = c.anim.status as i32;
            let at = c.position;
            if status == anim(A_DROP, true) {
                play_landing(w, s, at, LOUD);
            } else if status == anim(A_FALL, true) {
                play_landing(w, s, at, QUIET);
            }
        }
    } else {
        st_mut(c).raise(AIRBORNE);
    }
}

/// Its animation for the frame (hanged_scratcher.rs:1117-1155): first the durations of the animations its states pace
/// written into its anim table (the attacks by difficulty, the run and the walk by its speed, the walk at least 9
/// keyframes a second while it turns, standing and hanging by its control state, the falls at the shared pace); then its
/// skeleton placed and its animation played.
fn animate(w: &mut World, who: usize) {
    let t = table(w);
    let delta_time = w.clock.delta_time;
    let difficulty = w.save.difficulty;
    let fall_pace = w.chars.hanged_scratchers.fall_anim_speed;
    let c = &mut w.chars.list[who];
    c.rotation[1] = wrap_signed(c.rotation[1] as i32) as i16;
    let keyframe = c.anim.time >> 12;
    let by_difficulty = |normal: f32, easy: f32, hard: f32| match difficulty {
        NORMAL => q12(normal),
        EASY => q12(easy),
        _ => q12(hard),
    };
    let status = c.anim.status;
    let duration = match status {
        9 => Some(by_difficulty(19.5, 19.5, 26.0)),
        10 => Some(by_difficulty(12.0, 8.0, 18.0)),
        11 => Some(by_difficulty(23.0, 15.0, 34.0)),
        19 => Some(if keyframe != 173 { q12(12.0) } else { q12(4.5) }),
        47 => Some(if keyframe == 173 { q12(3.0) } else { q12(9.0) }),
        23 => Some(if (192..=193).contains(&keyframe) { q12(2.5) } else { q12(4.5) }),
        21 | 33 => Some(fall_pace),
        29 | 31 => Some(match c.control_state {
            HANG => q12(1.2),
            LIE_IN_WAIT => q12(2.4),
            _ => q12(3.5),
        }),
        35 => Some(mul(c.move_speed, q12(4.4)).max(q12(2.0))),
        37 => {
            let pace = mul(c.move_speed, q12(6.0));
            Some(if c.rotation[1] != st(c).last_heading { pace.max(q12(9.0)) } else { pace })
        }
        _ => None,
    };
    if let Some(duration) = duration {
        w.chars.map_anims[t][status as usize].duration = Duration::Constant(duration);
    }
    let info = w.chars.map_anims[t][status as usize];
    let data = w.data.clone();
    let super::Chars { list, models, .. } = &mut w.chars;
    let c = &mut list[who];
    if let Some(m) = models.kind_mut(c.kind)
        && let Some(file) = m.anim_file.clone()
    {
        let (rotation, translation) = maths::place(&data, c.position, c.rotation.map(|r| r as i32));
        m.bones.fit(1);
        let root = &mut m.bones.list[0];
        root.local = Transform { rotation, translation };
        root.fresh = 0;
        anim::play(&mut c.anim, &info, &Pose::of(&file), &mut m.bones, delta_time, &mut || 0);
    }
    let rotation = c.rotation[1];
    st_mut(c).last_heading = rotation;
}

/// How many of `conditions` hold.
fn count(conditions: &[bool]) -> i32 {
    conditions.iter().filter(|&&c| c).count() as i32
}

/// Its collision shape for the frame (hanged_scratcher.rs:1162-1302): from its animation's keyframes, by the animation's
/// time (noting the animation in `shape_from`), or from the last such animation's keyframe into the next; then turned by
/// its heading. Unless its collision state is left, it collides as state 4 while it falls off the ground (not fallen,
/// alive), else 2.
fn update_shape(w: &mut World, who: usize) {
    let data = w.data.clone();
    let tables = data
        .maps
        .map(&w.map.name)
        .and_then(|m| m.kind_tables(CHARACTER))
        .unwrap_or_else(|| panic!("the running map {} has no Hanged Scratcher's tables", w.map.name));
    let rows = tables.shapes(KEYFRAMES);
    let c = &mut w.chars.list[who];
    let status = c.anim.status as i32;
    let keyframe = c.anim.time >> 12;
    let from = st(c).shape_from as i32;
    let row = |r: i32| -> &ShapeKeyframe {
        usize::try_from(r)
            .ok()
            .and_then(|r| rows.get(r))
            .unwrap_or_else(|| panic!("the Hanged Scratcher's shape: status {status} reads row {r} of {}", rows.len()))
    };
    // Between rows `a` and `b` by the animation's time.
    let between = |c: &mut Character, a: i32, b: i32| blend_shape(c, row(a), row(b));
    // Note the status followed.
    let note = |c: &mut Character| st_mut(c).shape_from = status as u8;
    match status {
        8 => between(c, R_HANGING, R_STRIKE),
        9 => {
            note(c);
            let k = keyframe - 98;
            between(c, R_STRIKE + k, R_STRIKE + k + 1);
        }
        20 => between(c, R_HANGING, R_DROP),
        21 => {
            note(c);
            let k = keyframe - 176;
            let a = k - count(&[k >= 12, k >= 14]);
            let b = k + 1 - count(&[k >= 11, k >= 13, k >= 14]);
            between(c, R_DROP + a, R_DROP + b);
        }
        24 => {
            if from == 21 {
                between(c, R_DROP_END, R_LYING_DROPPED);
            } else {
                set_shape(c, row(R_LYING_DROPPED));
            }
        }
        12 | 13 | 25 | 38 | 39 | 42 | 43 => {
            if status == 43 {
                note(c);
            }
            set_shape(c, row(R_LYING_DROPPED));
        }
        16 => set_shape(c, row(R_HIT_HANGING)),
        17 => {
            note(c);
            let k = keyframe - 154;
            let a = if k >= 7 {
                keyframe - 158
            } else if k >= 3 {
                2
            } else {
                (k == 2) as i32
            };
            let b = if k >= 6 {
                k - 3 - (k == 10) as i32
            } else if k >= 3 {
                2
            } else {
                k
            };
            between(c, R_HIT_HANGING + a, R_HIT_HANGING + b);
        }
        28 => {
            if from == 9 {
                between(c, R_STRIKE_END, R_HANGING);
            } else if from == 17 {
                between(c, R_HIT_HANGING_END, R_HANGING);
            } else {
                set_shape(c, row(R_HANGING));
            }
        }
        29 | 34 | 35 => {
            if status == 35 {
                note(c);
            }
            set_shape(c, row(R_HANGING));
        }
        32 => between(c, R_HANGING, R_FALL),
        33 => {
            note(c);
            let k = keyframe - 244;
            between(c, R_FALL + k, R_FALL + k + 1);
        }
        26 => {
            if from == 23 {
                between(c, R_COLLAPSE_END, R_LYING_WOUNDED);
            } else {
                set_shape(c, row(R_LYING_WOUNDED));
            }
        }
        14 | 15 | 27 | 40 | 41 | 44 | 45 => {
            if status == 45 {
                note(c);
            }
            set_shape(c, row(R_LYING_WOUNDED));
        }
        18 | 46 => set_shape(c, row(R_RECOIL)),
        19 | 47 => {
            st_mut(c).shape_from = 19;
            let k = keyframe - 166;
            let a = k - count(&[k > 0, k >= 4, k >= 5]);
            let b = k - count(&[k >= 3, k >= 4, k >= 8]);
            between(c, R_RECOIL + a, R_RECOIL + b);
        }
        22 => {
            let start = if from == 31 { R_STANDING } else { R_RECOIL_END };
            between(c, start, R_COLLAPSE);
        }
        23 => {
            note(c);
            let k = keyframe - 192;
            let a = k - count(&[k >= 2, k >= 8]);
            let b = k + 1 - count(&[k > 0, k >= 7, k >= 8]);
            between(c, R_COLLAPSE + a, R_COLLAPSE + b);
        }
        30 => {
            if from == 33 {
                between(c, R_FALL_END, R_STANDING);
            } else if from == 19 {
                between(c, R_RECOIL_END, R_STANDING);
            } else {
                set_shape(c, row(R_STANDING));
            }
        }
        31 | 36 | 37 => set_shape(c, row(R_STANDING)),
        2..=7 | 48..=53 => set_shape(c, row(R_ENTRANCE)),
        10 => set_shape(c, row(R_SWIPE)),
        11 => {
            let k = keyframe - 116;
            // The row after the last is the last: the game reads past its table only on the swipe's last keyframe,
            // where that row's weight is 0.
            between(c, R_SWIPE + k, (R_SWIPE + k + 1).min(R_LAST));
        }
        _ => {}
    }
    turn_shape_offsets(&data, c);
    if !st(c).has(COLLISION_LEFT) {
        let falls = c.flags & combat::FALLEN == 0 && c.health > 0 && st(c).has(WILL_FALL) && st(c).has(AIRBORNE);
        c.shape.state = if falls { STATE_4 } else { STATE_2 };
    }
}

// ---- Its sounds ----------------------------------------------------------------------------------------------------------

/// One time in `chance`, Harry over `beyond` away, a call, then none for 3.5 seconds plus up to `span`; else the time
/// before it may call again runs down.
fn maybe_call(w: &mut World, s: &mut Services<'_>, who: usize, chance: i32, beyond: i32, span: i32) {
    let time = w.clock.delta_time as i16;
    let at = w.chars.list[who].position;
    let call_timer = st(&w.chars.list[who]).call_timer;
    if call_timer == 0 {
        if roll(w, chance) == 0 && distance_to_harry(w, who) > beyond {
            let wait = (w.random.next_15_bits() % span + q12(3.5)) as i16;
            st_mut(&mut w.chars.list[who]).call_timer = wait;
            requests::play_at(w, s, SFX_CALL, at, LOUD, 0);
        }
    } else {
        let left = call_timer.wrapping_sub(time);
        st_mut(&mut w.chars.list[who]).call_timer = if left < 0 { 0 } else { left };
    }
}

/// A step's pitch: up to 15 at random, plus its speed over `pace` (4.12) over 32, plus `base`.
fn pitch(w: &mut World, who: usize, pace: i32, base: i32) -> i8 {
    let random = roll(w, 16);
    (random + ((w.chars.list[who].move_speed.wrapping_shl(12) / pace) >> 5) + base) as i8
}

/// Once while the keyframe is `in_range` (`stepped` notes it), a step at its place; out of range the note is cleared.
#[allow(clippy::too_many_arguments)]
fn step_in(
    w: &mut World, s: &mut Services<'_>, who: usize, stepped: fn(&mut HangedScratcher) -> &mut u8, in_range: bool, loudness: i32, pace: i32,
    base: i32,
) {
    let c = &mut w.chars.list[who];
    let at = c.position;
    if in_range {
        if *stepped(st_mut(c)) == 0 {
            let p = pitch(w, who, pace, base);
            requests::play_pitched_at(w, s, SFX_STEP, at, loudness, p);
            *stepped(st_mut(&mut w.chars.list[who])) = 1;
        }
    } else {
        *stepped(st_mut(c)) = 0;
    }
}

/// Its sounds (hanged_scratcher.rs:1313-1404): its cry of pain 0.3 seconds after a hit (then quiet for 0.75 seconds), the
/// cries its states ask for (then quiet for half a second); now and then a call when Harry is away (hanging: one time in
/// 512 over 6.5 metres away, then none for 3.5 to 8 seconds; on the floor: one in 256 over 4.5 metres, then none for 3.5
/// to 7.5); its steps at the crawl's and the walk's keyframes, pitched up with its speed, and three as it jumps down from
/// a wall.
fn play_sounds(w: &mut World, s: &mut Services<'_>, who: usize) {
    let time = w.clock.delta_time as i16;
    let c = &mut w.chars.list[who];
    let at = c.position;
    let cry_timer = st(c).cry_timer;
    if cry_timer > 0 {
        let left = cry_timer.wrapping_sub(time);
        st_mut(c).cry_timer = if left <= 0 { 0 } else { left };
    } else if cry_timer < 0 {
        let left = cry_timer.wrapping_add(time);
        if left >= 0 {
            st_mut(c).cry_timer = q12(0.75) as i16;
            requests::play_at(w, s, SFX_PAIN, at, LOUD, 0);
        } else {
            st_mut(c).cry_timer = left;
        }
    } else {
        if st(c).has(CRY_DUE) {
            let sound = if st(c).has(AIRBORNE) { SFX_AIRBORNE_CRY } else { SFX_CRY };
            st_mut(c).cry_timer = q12(0.5) as i16;
            requests::play_at(w, s, sound, at, LOUD, 0);
        } else if st(c).has(HIT) {
            st_mut(c).cry_timer = q12(-0.3) as i16;
        }
        match w.chars.list[who].control_state {
            HANG | WAIT_FOR_SIGNAL => maybe_call(w, s, who, 512, q12(6.5), q12(8.0) - q12(3.5)),
            HANG_STILL | CRAWL | LIE_IN_WAIT | IDLE | WALK_TO_HARRY => maybe_call(w, s, who, 256, q12(4.5), q12(7.5) - q12(3.5)),
            _ => {}
        }
    }
    let c = &mut w.chars.list[who];
    st_mut(c).lower(HIT | CRY_DUE);
    let keyframe = c.anim.time >> 12;
    let status = c.anim.status as i32;
    let at = c.position;
    match status {
        35 => {
            step_in(w, s, who, |st| &mut st.step_1, (272..=273).contains(&keyframe), QUIETEST, q12(3.0), 88);
            step_in(w, s, who, |st| &mut st.step_2, keyframe == 276 || keyframe == 267, QUIETEST, q12(3.0), 88);
        }
        37 => {
            step_in(w, s, who, |st| &mut st.step_1, (285..=286).contains(&keyframe), LOUD, q12(2.8), 120);
            step_in(w, s, who, |st| &mut st.step_2, (277..=278).contains(&keyframe), LOUD, q12(2.8), 120);
        }
        3 => {
            // Jumping down from a wall: steps at keyframes 11, 22 and 33.
            let sounded = st(c).step_1;
            if sounded < 3 {
                let first = (sounded as i32 + 1) * 11;
                if keyframe >= first && keyframe < first + 2 {
                    requests::play_pitched_at(w, s, SFX_STEP, at, LOUD, -16);
                    st_mut(&mut w.chars.list[who]).step_1 = sounded + 1;
                }
            }
        }
        _ => {
            st_mut(c).step_2 = 0;
            st_mut(c).step_1 = 0;
        }
    }
}

#[cfg(test)]
mod tests;
