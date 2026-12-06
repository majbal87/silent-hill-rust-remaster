// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The characters other than Harry, as many as the map has (decisions NOCAP, MOVE): each in its place in a list with
//! no fixed count (a place emptied when its character goes, taken again by the next to come, the list growing when
//! none is free), their models and animations by kind (`models`), spawning (`spawn`), the update of each in the
//! game's order with the running map's update for its kind, its drawing through the scene right after its update
//! (decision CHARS-DRAW), the collision space every piece asks (`with_space`), the footsteps (`footsteps`), the
//! helpers every kind's code shares (`enemy`; the move and the shape are `physics::movement`'s), each character's own
//! values by its kind (`KindState`), and each kind's own logic (`cheryl`, `stalker`; `Update` names every kind's).
//!
//! Facts: the translation's actor/common.rs (spawning, the update, the shared helpers), actor/npc/mod.rs and
//! actor/npc/cheryl.rs (the story characters' helpers and Cheryl), actor/player/sounds.rs:79-183 (the footsteps),
//! gfx/chara_model.rs (the models and their drawing), anim/skeleton.rs:276-363 (the parts drawn).

pub mod air_screamer;
mod alessa;
mod bloody_incubator;
mod bloody_lisa;
mod bloodsucker;
mod cat;
mod cheryl;
mod creeper;
mod cybil;
mod dahlia;
pub mod enemy;
mod floatstinger;
mod flauros;
mod footsteps;
mod ghost_child_alessa;
mod ghost_doctor;
mod groaner;
pub mod hanged_scratcher;
pub mod incubator;
mod incubator_cutscene;
pub mod incubus;
mod kaufmann;
mod lisa;
mod little_incubus;
mod larval_stalker;
mod locker_body;
mod models;
pub mod monster_cybil;
mod on_back;
pub mod on_harry;
pub mod npc;
mod parasite;
mod puppet_nurse;
mod romper;
pub mod shape;
mod spawn;
mod split_head;
mod stalker;
#[cfg(test)]
mod story_tests;
pub mod twinfeeler;

use engine::Services;

use engine::named::Value;

use crate::anim::{AnimInfo, Duration, ModelAnim, Playback};
use crate::environment::FLASHLIGHT_ALLOWED;
use crate::maths::{self, Random};
use crate::physics::{Body, Physics, Shape, Space};
use crate::records::maps::CharacterAnim;
use crate::{World, maps};

pub use footsteps::{footstep_sound, play_footsteps};
pub use models::{
    CharacterModels, Drawn, DrawnCharacter, DrawnHeld, KindModel, draw_harry, finish_loads, free_models, hand_over, load_map_characters,
    load_model, load_model_with_animation, set_blend, set_see_through, swap_meshes,
};
pub(crate) use spawn::ground_height as ground_height_at_place;
pub use spawn::{clear, despawn, mark_enemy_killed, move_spawn, set_spawn_flags, spawn, spawn_nearby};
pub use split_head::{add_move as split_head_add_move, was_wounded as split_head_was_wounded};
#[cfg(test)]
pub(crate) use models::picture_names;

/// Character kinds: none, Harry, the last enemy (kinds up to it are enemies), Cheryl, the padlock (a character the
/// update leaves alone).
pub const NONE: i32 = 0;
pub const HARRY: i32 = 1;
pub const LAST_ENEMY: i32 = 24;
pub const CHERYL: i32 = 28;
pub const PADLOCK: i32 = 44;

/// A character's flags: holding still, hidden, it took damage this frame, it is dead, the radio ignores it.
pub const HOLDING_STILL: i16 = 2;
pub const HIDDEN: i16 = 16;
pub const DAMAGED: i16 = 32;
pub const DEAD: i16 = 64;
pub const NO_RADIO_STATIC: i16 = 256;

/// A map kind's flags: one or two chunks active (with indoors: a small, dark interior), indoors.
const FEW_CHUNKS: u8 = 1 | 2;
const INTERIOR: u8 = 4;

/// The characters' state.
#[derive(Clone, Debug, Default)]
pub struct Chars {
    /// The characters, each in its place (a place's number is its body's in the collision space).
    pub list: Vec<Character>,
    /// The models and animations loaded, by kind.
    pub models: CharacterModels,
    /// The characters drawn this step, for the hand-over.
    pub drawn: Drawn,
    /// The running map's anim tables, fresh each time the map's file is read (the game writes into them as it runs).
    pub map_anims: Vec<Vec<AnimInfo>>,
    /// Each spawn point whose character is out.
    pub spawned: Vec<bool>,
    /// The running map's spawn points' flags as its code set them (`set_spawn_flags`; none: the map file's), fresh
    /// each time the map's file is read.
    pub spawn_flags: Vec<Option<i8>>,
    /// The running map's spawn points moved by its code (`move_spawn`): by point, where it stands now.
    pub spawn_moves: Vec<Option<(i32, i32)>>,
    /// How many enemies may be out at once (set to 5 as a map is entered; a map's code may change it).
    pub limit: usize,
    /// The first spawn group's kind as the map's code set it (none: the map file's), fresh as the map's file is read.
    pub first_group_kind: Option<i8>,
    /// The spawn set the map's code put in place of its spawn points (none: the map file's own; fresh each time the
    /// map's file is read).
    pub spawn_set: Option<usize>,
    /// The ids given so far: a character made in a place takes the next (`new_id`), from 1; 0 is an empty place's,
    /// never a character's (our list is followed by id where the original's is by place).
    pub next_id: i32,
    /// How far Cheryl turns this frame (256ths of a step, turned to 16ths as she turns).
    pub cheryl_turn: i32,
    /// What the map's grey children share: where they expect Harry to be, and their group flags.
    pub stalkers: stalker::Pack,
    /// What the place's Air Screamers share: their one work area (cleared as the place's file is read).
    pub air_screamers: air_screamer::Work,
    /// What the place's Floatstinger keeps with the place (cleared as the place's file is read).
    pub floatstinger: floatstinger::Work,
    /// Dahlia's blood has spilt in her state 19.
    pub dahlia_blood_spilt: bool,
    /// Kaufmann's shot has fired in his state 7.
    pub kaufmann_shot: bool,
    /// What the place's Twinfeeler keeps (cleared as the place's file is read).
    pub twinfeeler: twinfeeler::Work,
    /// The place's Incubator runs the fight's update (the game swaps its update function).
    pub incubator_in_fight: bool,
    /// What the place's Creepers share (cleared as the place's file is read).
    pub creepers: creeper::Shared,
    /// What the place's Hanged Scratchers share (cleared as the place's file is read).
    pub hanged_scratchers: hanged_scratcher::Shared,
    /// What the place's Rompers share (fresh as the place's file is read).
    pub rompers: romper::Shared,
    /// The parasite in possessed Cybil's torn back, and her back once saved (a feature, not the game's: on_back.rs).
    pub on_back: on_back::OnBack,
    /// Harry's flashlight and radio as the owner designed them in SH Studio (a feature, not the game's: on_harry.rs).
    pub on_harry: on_harry::OnHarry,
}

/// A character in its place.
#[derive(Clone, Debug, Default)]
pub struct Character {
    /// Its id, kept while it lives.
    pub id: i32,
    /// Its place is taken (the game's mark of a used place, apart from its kind).
    pub used: bool,
    /// Its kind (`NONE`: the place is free).
    pub kind: i32,
    /// The spawn point it came from.
    pub spawn_point: i32,
    /// Its model's control state and the step in it.
    pub control_state: u8,
    pub state_step: u8,
    pub anim: ModelAnim,
    /// Where it is: x, y, z in 4096ths of a metre (y down).
    pub position: [i32; 3],
    /// Its rotation: x, y, z (4096 to a turn).
    pub rotation: [i16; 3],
    /// The heading it moves along.
    pub heading: i16,
    /// How fast it moves and falls (4096ths of a metre a second).
    pub move_speed: i32,
    pub fall_speed: i32,
    pub health: i32,
    /// The damage it took this frame.
    pub damage: i32,
    /// The attack that hit it last.
    pub attack_received: i32,
    pub flags: i16,
    /// How long it has been dead, counted by the camera (0 when it appears).
    pub death_time: u16,
    /// How far it is dimmed toward black while drawn (4096ths).
    pub fade: i16,
    /// Its model's palette.
    pub palette: u8,
    pub shape: Shape,
    pub npc: Npc,
    /// Its kind's own values (none until its kind's code first keeps one; cleared with the place).
    pub kind_state: KindState,
    /// Its attack.
    pub attack: crate::combat::Attack,
    /// The push a hit gives it this frame (x, y, z), beside its damage.
    pub push: [i32; 3],
    /// A rule placed it since it was last drawn (wrote its place: it did not walk there). The picture's, not the game's:
    /// the pictures between that step and the one before show it where it is, never on the way (`models::draw` takes
    /// the mark). Every rule that places a character sets it.
    pub placed: bool,
}

/// A story character's control: its state, the step of its path walk, frozen, the mark set when its animation is reset
/// or its path walk ends (cleared when its movement stops), a reset asked by a script, its flags (footsteps and a
/// sound played), the speed a script set and its own speed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Npc {
    pub control_state: i32,
    pub path_step: i32,
    pub frozen: i32,
    pub anim_reset: i32,
    pub reset_control_state: i32,
    pub flags: i32,
    pub script_speed: i16,
    pub move_speed: i16,
}

/// A character's own values by its kind (the game keeps them in one place every kind reads its own way; here each
/// kind's are its own type). A kind with no values of its own has none; each kind adds its variant as it lands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum KindState {
    #[default]
    None,
    /// A grey child's (`stalker`).
    Stalker(stalker::Stalker),
    /// Cybil's (`cybil`).
    Cybil(cybil::Cybil),
    /// An Air Screamer's (`air_screamer`).
    AirScreamer(air_screamer::AirScreamer),
    /// A Groaner's (`groaner`).
    Groaner(groaner::Groaner),
    /// Split Head's (`split_head`).
    SplitHead(split_head::SplitHead),
    /// The Floatstinger's (`floatstinger`).
    Floatstinger(floatstinger::Floatstinger),
    /// The Twinfeeler's (`twinfeeler`).
    Twinfeeler(twinfeeler::Twinfeeler),
    /// Monster Cybil's (`monster_cybil`).
    MonsterCybil(monster_cybil::MonsterCybil),
    /// The Incubator's (`incubator`).
    Incubator(incubator::Incubator),
    /// The Incubus's (`incubus`).
    Incubus(incubus::Incubus),
    /// A Creeper's (`creeper`).
    Creeper(creeper::Creeper),
    /// A Larval Stalker's (`larval_stalker`).
    LarvalStalker(larval_stalker::LarvalStalker),
    /// A Romper's (`romper`).
    Romper(romper::Romper),
    /// A Puppet Nurse's or Doctor's (`puppet_nurse`).
    PuppetNurse(puppet_nurse::PuppetNurse),
    /// A Bloodsucker's (`bloodsucker`).
    Bloodsucker(bloodsucker::Bloodsucker),
    /// A Hanged Scratcher's (`hanged_scratcher`).
    HangedScratcher(hanged_scratcher::HangedScratcher),
    /// The cat's (`cat`).
    Cat(cat::Cat),
}

/// The running map's update for a character's kind: the game's update functions, one each (a place's table names
/// which its kinds run: map0_s00 runs `Stalker` for kinds 7 to 9). The enemies, kinds 2 to 24 (an update a few kinds
/// share is named once: the Air Screamer's runs the Night Flutter, the Puppet Nurse's the Puppet Doctor), then the
/// story characters and the other kinds with code of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Update {
    AirScreamer,
    Groaner,
    LarvalStalker,
    Stalker,
    HangedScratcher,
    Creeper,
    Romper,
    SplitHead,
    Floatstinger,
    PuppetNurse,
    PuppetDoctor,
    Twinfeeler,
    Bloodsucker,
    Incubus,
    MonsterCybil,
    LockerDeadBody,
    Cybil,
    Cheryl,
    Cat,
    Dahlia,
    Lisa,
    BloodyLisa,
    Alessa,
    GhostChildAlessa,
    Incubator,
    BloodyIncubator,
    Kaufmann,
    Flauros,
    LittleIncubus,
    GhostDoctor,
    Parasite,
}

/// The running map's update `update` run for the character in place `who`. An update whose kind has not landed yet
/// does nothing (no place's table names it until it lands).
fn run_update(w: &mut World, s: &mut Services<'_>, who: usize, update: Update) {
    match update {
        Update::Cheryl => cheryl::update(w, s, who),
        Update::Stalker => stalker::update(w, s, who),
        Update::Cybil => cybil::update(w, s, who),
        Update::AirScreamer => air_screamer::update(w, s, who),
        Update::Creeper => creeper::update(w, s, who),
        Update::LarvalStalker => larval_stalker::update(w, s, who),
        Update::Romper => romper::update(w, s, who),
        Update::PuppetNurse => puppet_nurse::update(w, s, who),
        Update::PuppetDoctor => puppet_nurse::update_doctor(w, s, who),
        Update::Bloodsucker => bloodsucker::update(w, s, who),
        Update::HangedScratcher => hanged_scratcher::update(w, s, who),
        Update::Cat => cat::update(w, s, who),
        Update::LockerDeadBody => locker_body::update(w, s, who),
        Update::Groaner => groaner::update(w, s, who),
        Update::Dahlia => dahlia::update(w, s, who),
        Update::Lisa => lisa::update(w, s, who),
        Update::BloodyLisa => bloody_lisa::update(w, s, who),
        Update::Alessa => alessa::update(w, s, who),
        Update::GhostChildAlessa => ghost_child_alessa::update(w, who),
        Update::Kaufmann => kaufmann::update(w, s, who),
        Update::GhostDoctor => ghost_doctor::update(w, who),
        Update::SplitHead => split_head::update(w, s, who),
        Update::Floatstinger => floatstinger::update(w, s, who),
        Update::Twinfeeler => twinfeeler::update(w, s, who),
        Update::MonsterCybil => monster_cybil::update(w, s, who),
        Update::Parasite => parasite::update(w, s, who),
        Update::Incubator => incubator::update(w, s, who),
        Update::BloodyIncubator => bloody_incubator::update(w, s, who),
        Update::Incubus => incubus::update(w, s, who),
        Update::LittleIncubus => little_incubus::update(w, s, who),
        Update::Flauros => flauros::update(w, s, who),
    }
}

/// The collision space of the frame handed to `f`: the map's set-up active chunks and what lies at a point, every
/// character in its list order then Harry (a character's place in the list is its body's number, Harry's the list's
/// length), with the collision's state and the random numbers. What `f` gives back is applied by the caller.
pub fn with_space<R>(w: &mut World, f: impl FnOnce(&mut Physics, &Space<'_>, &mut Random) -> R) -> R {
    let World { data, map, chars, harry, random, .. } = w;
    let crate::map::Map { physics, chunks, .. } = map;
    let placed = chunks.placed();
    let under = |x: i32, z: i32| chunks.under(x, z);
    let mut bodies: Vec<Body<'_>> = chars
        .list
        .iter()
        .map(|c| Body { kind: c.kind, harry: false, health: c.health, position: c.position, heading: c.rotation[1] as i32, shape: &c.shape })
        .collect();
    bodies.push(Body { kind: HARRY, harry: true, health: harry.health, position: harry.position, heading: harry.rotation[1] as i32, shape: &harry.shape });
    let space = Space { data, chunks: &placed, under: &under, bodies: &bodies };
    f(physics, &space, random)
}

/// The running map's anim tables taken fresh from its record, as the game reads the map's file (decision CHARDATA).
pub fn load_map_anims(w: &mut World) {
    let tables = w.data.maps.map(&w.map.name).map(|m| m.anim_tables.as_slice()).unwrap_or_default();
    w.chars.map_anims = tables.iter().map(|t| t.iter().map(anim_info).collect()).collect();
    w.chars.stalkers = stalker::Pack::default();
    w.chars.air_screamers = air_screamer::Work::default();
    w.chars.twinfeeler = twinfeeler::Work::default();
    w.chars.floatstinger = floatstinger::Work::default();
    w.chars.creepers = creeper::Shared::default();
    w.chars.hanged_scratchers = hanged_scratcher::Shared::default();
    w.chars.rompers = romper::Shared::default();
    w.chars.spawn_flags.clear();
    w.chars.spawn_moves.clear();
    w.chars.spawn_set = None;
    w.chars.incubator_in_fight = false;
    w.effects.bolts = Default::default();
    w.chars.first_group_kind = None;
}

/// A new character's id: the next of those given, from 1 (0 is an empty place's, so a lookup by id never finds one).
pub fn new_id(chars: &mut Chars) -> i32 {
    chars.next_id = chars.next_id.wrapping_add(1);
    chars.next_id
}

/// Place `place` marked as taken by the map's code (a place kept from being filled, the list grown to it).
pub fn reserve_place(w: &mut World, place: usize) {
    if w.chars.list.len() <= place {
        w.chars.list.resize(place + 1, Character::default());
    }
    w.chars.list[place].used = true;
}

/// A converted entry as the game plays it.
fn anim_info(a: &CharacterAnim) -> AnimInfo {
    let playback = match a.playback {
        CharacterAnim::LOOP => Playback::Loop,
        CharacterAnim::BLEND_LINEAR => Playback::BlendLinear,
        _ => Playback::Once,
    };
    AnimInfo {
        playback,
        status: a.status,
        link_status: a.link_status,
        duration: if a.variable { Duration::Variable } else { Duration::Constant(a.duration) },
        start_keyframe: a.start_keyframe,
        end_keyframe: a.end_keyframe,
    }
}

/// The running map's kind number and that kind's flags.
fn map_kind(w: &World) -> (i32, u8) {
    let kind = w.data.maps.map(&w.map.name).map_or(0, |m| m.kind);
    let flags = usize::try_from(kind).ok().and_then(|k| w.data.maps.kinds.get(k)).map_or(0, |k| k.flags);
    (kind, flags)
}

/// `x` squared, 4.12 (the product in 64 bits).
fn square_q12(x: i32) -> i32 {
    ((x as i64 * x as i64) >> 12) as i32
}

/// The characters' values on the named line, by name: the map's limit, the next id, Cheryl's turn, the spawn points
/// out, what the grey children share, the running map's anim tables (their keyframes and speeds, which the characters
/// write as they play); then each place in the list (`chars.<place>.<value>`): its own values, its shape, its story
/// character's control, its attack, and its kind's own values (a grey child's `stalker.*`).
pub fn named(w: &World) -> Vec<(String, Value)> {
    let mut v: Vec<(String, Value)> = Vec::new();
    let mut put = |name: String, value: Value| v.push((name, value));
    let int = |n: i64| Value::Int(n);
    let ints = |xs: &[i64]| Value::List(xs.iter().map(|&n| Value::Int(n)).collect());
    let ch = &w.chars;
    put("chars.limit".into(), int(ch.limit as i64));
    put("chars.next_id".into(), int(ch.next_id as i64));
    put("chars.cheryl_turn".into(), int(ch.cheryl_turn as i64));
    put("chars.dahlia_blood_spilt".into(), int(ch.dahlia_blood_spilt as i64));
    put("chars.kaufmann_shot".into(), int(ch.kaufmann_shot as i64));
    put("chars.spawned".into(), ints(&ch.spawned.iter().map(|&o| o as i64).collect::<Vec<_>>()));
    stalker::named_pack(&ch.stalkers, &mut put);
    air_screamer::named_work(&ch.air_screamers, &mut put);
    twinfeeler::named_work(&ch.twinfeeler, &mut put);
    floatstinger::named_work(&ch.floatstinger, &mut put);
    creeper::named_shared(&ch.creepers, &mut put);
    hanged_scratcher::named_shared(&ch.hanged_scratchers, &mut put);
    romper::named_shared(&ch.rompers, &mut put);
    let tables = ch
        .map_anims
        .iter()
        .map(|t| {
            Value::List(
                t.iter()
                    .map(|a| {
                        let duration = match a.duration {
                            Duration::Constant(d) => int(d as i64),
                            Duration::Variable => Value::Text("variable".into()),
                        };
                        Value::List(vec![int(a.start_keyframe as i64), int(a.end_keyframe as i64), duration])
                    })
                    .collect(),
            )
        })
        .collect();
    put("chars.map_anims".into(), Value::List(tables));
    put("chars.count".into(), int(ch.list.len() as i64));
    for (i, c) in ch.list.iter().enumerate() {
        let mut at = |name: &str, value: Value| put(format!("chars.{i}.{name}"), value);
        for (name, n) in [
            ("id", c.id as i64),
            ("used", c.used as i64),
            ("kind", c.kind as i64),
            ("spawn_point", c.spawn_point as i64),
            ("control_state", c.control_state as i64),
            ("state_step", c.state_step as i64),
            ("anim.status", c.anim.status as i64),
            ("anim.map_status_start", c.anim.map_status_start as i64),
            ("anim.unlocked", c.anim.unlocked as i64),
            ("anim.visible", c.anim.visible as i64),
            ("anim.time", c.anim.time as i64),
            ("anim.keyframe", c.anim.keyframe as i64),
            ("anim.alpha", c.anim.alpha as i64),
            ("heading", c.heading as i64),
            ("move_speed", c.move_speed as i64),
            ("fall_speed", c.fall_speed as i64),
            ("health", c.health as i64),
            ("damage", c.damage as i64),
            ("attack_received", c.attack_received as i64),
            ("flags", c.flags as i64),
            ("death_time", c.death_time as i64),
            ("fade", c.fade as i64),
            ("palette", c.palette as i64),
        ] {
            at(name, int(n));
        }
        at("position", ints(&c.position.map(|x| x as i64)));
        at("rotation", ints(&c.rotation.map(|x| x as i64)));
        at("push", ints(&c.push.map(|x| x as i64)));
        let s = &c.shape;
        let shape = [
            s.top, s.bottom, s.height, s.eyes, s.radius, s.outer_radius, s.box_x, s.box_z, s.cylinder_x, s.cylinder_z,
        ];
        let mut shape: Vec<i64> = shape.iter().map(|&x| x as i64).collect();
        shape.push(s.state as i64);
        at("shape", ints(&shape));
        let extras = s
            .extras
            .iter()
            .map(|e| {
                let [x, y, z] = e.position;
                ints(&[x as i64, y as i64, z as i64, e.top as i64, e.bottom as i64, e.radius as i64, e.state as i64])
            })
            .collect();
        at("shape.extras", Value::List(extras));
        let n = &c.npc;
        let npc = [n.control_state, n.path_step, n.frozen, n.anim_reset, n.reset_control_state, n.flags];
        let mut npc: Vec<i64> = npc.iter().map(|&x| x as i64).collect();
        npc.extend([n.script_speed as i64, n.move_speed as i64]);
        at("npc", ints(&npc));
        let a = &c.attack;
        let mut attack = vec![
            a.phase as i64,
            a.kind as i64,
            a.hits as i64,
            a.shots_left as i64,
            a.shots_fired as i64,
            a.heading as i64,
            a.tilt as i64,
            a.last_heading as i64,
            a.last_tilt as i64,
            a.checked_until as i64,
        ];
        attack.extend(a.position.map(|x| x as i64));
        attack.extend(a.reach_from.iter().chain(&a.reach).flatten().map(|&x| x as i64));
        at("attack", ints(&attack));
        match &c.kind_state {
            KindState::None => {}
            KindState::Stalker(st) => stalker::named(st, &mut |name, value| at(name, value)),
            KindState::Cybil(st) => cybil::named(st, &mut |name, value| at(name, value)),
            KindState::AirScreamer(a) => air_screamer::named(a, &mut |name, value| at(name, value)),
            KindState::Groaner(g) => groaner::named(g, &mut |name, value| at(name, value)),
            KindState::SplitHead(st) => split_head::named(st, &mut |name, value| at(name, value)),
            KindState::Floatstinger(st) => floatstinger::named(st, &mut |name, value| at(name, value)),
            KindState::Twinfeeler(st) => twinfeeler::named(st, &mut |name, value| at(name, value)),
            KindState::MonsterCybil(st) => monster_cybil::named(st, &mut |name, value| at(name, value)),
            KindState::Incubator(st) => incubator::named(st, &mut |name, value| at(name, value)),
            KindState::Incubus(st) => incubus::named(st, &mut |name, value| at(name, value)),
            KindState::Creeper(st) => creeper::named(st, &mut |name, value| at(name, value)),
            KindState::LarvalStalker(st) => larval_stalker::named(st, &mut |name, value| at(name, value)),
            KindState::Romper(st) => romper::named(st, &mut |name, value| at(name, value)),
            KindState::PuppetNurse(st) => puppet_nurse::named(st, &mut |name, value| at(name, value)),
            KindState::Bloodsucker(st) => bloodsucker::named(st, &mut |name, value| at(name, value)),
            KindState::HangedScratcher(st) => hanged_scratcher::named(st, &mut |name, value| at(name, value)),
            KindState::Cat(st) => cat::named(st, &mut |name, value| at(name, value)),
        }
    }
    v
}

/// The characters' update, once a frame (common.rs:555-702): each enemy far from Harry goes (40 metres; 24 for a dead
/// one outside a small interior), the others shown or hidden by their distance (15 metres: from Harry where the
/// flashlight may be used, else from the camera); then each character's animation unlocked, its damaged flag, the
/// map's update for its kind between the spot flags, its death, and its drawing while shown. The radio's part (the
/// nearest enemies and their static) is the radio's.
pub fn update(w: &mut World, s: &mut Services<'_>) {
    finish_loads(w, s);
    on_back::load(w, s);
    let harry_x = w.harry.position[0] >> 6;
    let harry_z = w.harry.position[2] >> 6;
    let (map_type, map_flags) = map_kind(w);
    let small_interior = map_flags & INTERIOR != 0 && map_flags & FEW_CHUNKS > 0;
    let mut nearest = crate::sound::radio::Nearest::default();
    let harry_place = w.harry.position;
    // Each place's kind read as it is reached, the list's length too: a character another one's update puts in a new
    // place at the end gets its update this frame, as the game's walk over its places gives it (common.rs:598-601).
    let mut next = 0;
    while next < w.chars.list.len() {
        let k = next;
        next += 1;
        let kind = w.chars.list[k].kind;
        if kind == NONE || kind == PADLOCK {
            continue;
        }
        if kind <= LAST_ENEMY {
            let lit = w.environment.current.preset.flags & FLASHLIGHT_ALLOWED != 0;
            let camera = w.view.camera_world.translation.map(|c| c.wrapping_mul(16));
            let c = &mut w.chars.list[k];
            let dx = (c.position[0] >> 6).wrapping_sub(harry_x);
            let dz = (c.position[2] >> 6).wrapping_sub(harry_z);
            let distance = square_q12(dx).wrapping_add(square_q12(dz)) as u32;
            crate::sound::radio::consider(&mut nearest, k as i32, c.health, c.flags, c.position, harry_place, distance as i32, small_interior);
            let too_far = if !small_interior && c.health < 0 { 24 * 24 } else { 40 * 40 };
            if distance > too_far {
                c.kind = NONE;
                c.used = false;
                let point = c.spawn_point;
                spawn::set_spawned(&mut w.chars, point, false);
                continue;
            }
            c.anim.visible =
                !((lit && distance > 15 * 15) || (!lit && maths::camera_distance_sq_xz(camera, c.position) > 15 * 15));
        }
        w.chars.list[k].anim.unlocked = true;
        crate::combat::clear_attack_checked(&mut w.chars.list[k]);
        update_damaged_flag(&mut w.chars.list[k]);
        let [x, _, z] = w.chars.list[k].position;
        w.map.physics.apply_spot_flags(x, z, map_type);
        if let Some(update) = maps::character_update(w, w.chars.list[k].kind) {
            run_update(w, s, k, update);
        }
        w.map.physics.restore_flags();
        crate::combat::count_kill(w, k);
        die_if_killed(&mut w.chars.list[k]);
        crate::combat::check_attack_unless_checked(w, k);
        if w.chars.list[k].anim.visible {
            models::draw(w, k);
            on_back::draw(w, k);
        }
    }
    crate::sound::radio::update(w, s, &nearest, map_flags & INTERIOR == 0 || map_flags & FEW_CHUNKS == 0);
}

/// Its damaged flag set when it took damage this frame, cleared otherwise (common.rs:440).
fn update_damaged_flag(c: &mut Character) {
    if c.damage > 0 {
        c.flags |= DAMAGED;
    } else {
        c.flags &= !DAMAGED;
    }
}

/// Out of health, damaged and not dead yet: it dies (common.rs:452).
fn die_if_killed(c: &mut Character) {
    if c.health <= 0 && c.flags & (DAMAGED | DEAD) == DAMAGED {
        c.flags |= DEAD;
    }
}

/// `rate` scaled to this frame's time step (`rate` a frame at 30 frames a second).
fn pace(rate: i32, delta_time: i32) -> i32 {
    rate.wrapping_mul(delta_time) / 136
}

/// The anim status of animation `index`: playing it (`active`) or blending into it.
const fn anim_status(index: i32, active: bool) -> i32 {
    index << 1 | active as i32
}

/// Animation `index` started on its control state's first step, which moves on (npc/mod.rs:41-48).
fn start(c: &mut Character, index: i32, active: bool) {
    if c.state_step == 0 {
        c.anim.status = anim_status(index, active) as u8;
        c.state_step = c.state_step.wrapping_add(1);
    }
}

/// Back to control state 0 (its first step) when a script asked for it (npc/mod.rs:67-74).
fn reset_if_asked(c: &mut Character) {
    if c.npc.reset_control_state != 0 {
        c.npc.control_state = 0;
        c.state_step = 0;
        c.npc.reset_control_state = 0;
    }
}

/// Its own speed slowed to a stop (0.8 a second at 30 frames a second), not below 0 (npc/mod.rs:144-151).
fn slow_to_stop(c: &mut Character, delta_time: i32) {
    /// 0.4 metres a second (4.12).
    const SLOWING: i32 = 1638;
    if c.npc.move_speed != 0 {
        c.npc.move_speed = c.npc.move_speed.wrapping_sub(pace(SLOWING, delta_time).wrapping_mul(2) as i16);
        if c.npc.move_speed < 0 {
            c.npc.move_speed = 0;
        }
    }
}

/// Its collision shape cleared, its model's control state moved on, colliding as an NPC; the four values of its
/// control the game clears with it (the same place holds the player's ground and timers: common.rs:721-741).
fn reset_collision(c: &mut Character) {
    c.state_step = 0;
    let shape = &mut c.shape;
    shape.top = 0;
    shape.bottom = 0;
    shape.eyes = 0;
    shape.radius = 0;
    shape.outer_radius = 0;
    shape.cylinder_z = 0;
    shape.cylinder_x = 0;
    shape.box_z = 0;
    shape.box_x = 0;
    c.npc.control_state = 0;
    c.npc.path_step = 0;
    c.npc.frozen = 0;
    c.npc.anim_reset = 0;
    c.control_state = c.control_state.wrapping_add(1);
    shape.state = crate::physics::STATE_NPC;
}

/// What the characters' tests share: services on a records folder, the game's sine table, a world whose map holds one
/// chunk read through the file queue, Cheryl's table and a small animation.
#[cfg(test)]
pub(crate) mod testing {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use engine::Services;
    use engine::draw2d::Textures;
    use engine::loads::Loads;

    use crate::records::anims::{Anim, Bone as BindPose, Keyframe};
    use crate::records::chunks::{Chunk, Collision, CollisionCell, Corner, Edge, Entry, Numbers, Surface};
    use crate::records::maps::{CharacterAnim, Map, MapKind};
    use crate::records::pictures3d::{self, Pictures3d};
    use crate::{GameData, World};

    pub fn with_services<R>(data: &Path, f: impl FnOnce(&mut Services<'_>) -> R) -> R {
        let mut pace = engine::pace::Pace::new();
        let mut loads = Loads::new(data);
        let mut canvas = engine::draw2d::Canvas::new(crate::FIRST_SCREEN);
        let mut textures = Textures::new();
        let mut settings = engine::settings::Settings::open(Path::new("/nonexistent/settings.txt"));
        let mut saves = engine::save_files::Saves::none();
        let mut scene = engine::scene::Frame::default();
        let mut s = Services {
            pace: &mut pace,
            loads: &mut loads,
            canvas: &mut canvas,
            textures: &mut textures,
            scene: &mut scene,
            mixer: None,
            settings: &mut settings,
            saves: &mut saves,
        };
        f(&mut s)
    }

    pub fn sine() -> Vec<i16> {
        (0..4096).map(|i| ((i as f64 / 4096.0 * std::f64::consts::TAU).sin() * 4096.0).round() as i16).collect()
    }

    /// Cheryl's table as map0_s00's file holds it where the converter's test reads it (entry 0 a linear blend from
    /// the model's keyframe linking to 0, entry 5 her walk: a loop of keyframes 6 to 32 at 30 a second); the other
    /// entries made up for the tests (a blend into each animation, its loop after).
    pub fn cheryl_table() -> Vec<CharacterAnim> {
        let entry = |playback, status: u8, link_status, duration, start_keyframe, end_keyframe| CharacterAnim {
            playback,
            status,
            link_status,
            variable: false,
            duration,
            start_keyframe,
            end_keyframe,
        };
        let (blend, looped) = (CharacterAnim::BLEND_LINEAR, CharacterAnim::LOOP);
        vec![
            entry(blend, 0, 0, 40_960, -1, 0),
            entry(looped, 1, 255, 61_440, 0, 1),
            entry(blend, 2, 3, 40_960, -1, 0),
            entry(looped, 3, 255, 61_440, 0, 1),
            entry(blend, 4, 5, 40_960, -1, 6),
            entry(looped, 5, 255, 122_880, 6, 32),
            entry(blend, 6, 7, 40_960, -1, 33),
            entry(looped, 7, 255, 122_880, 33, 60),
        ]
    }

    /// Data with the sine table, map kind 0 (the town, tag THR) and map0_s00 of that kind with Cheryl's table and its
    /// four used spawn points; chunk file THRFF03 (file 0).
    pub fn data() -> GameData {
        let mut d = GameData { sine: sine(), ..GameData::default() };
        d.files = vec![Default::default()];
        let file = &mut d.files[0];
        (file.folder, file.name, file.kind) = ("BG".into(), "THRFF03".into(), "IPD".into());
        d.maps.kinds = vec![MapKind { chunk_models_file: -1, tag: "THR".into(), ..MapKind::default() }];
        d.maps.maps = vec![Map { name: "map0_s00".into(), kind: 0, anim_tables: vec![cheryl_table()], ..Map::default() }];
        d
    }

    /// A world on `data`, on map0_s00, at 30 frames a second, the collision reset.
    pub fn world(data: GameData) -> World {
        let mut w = World::new(Arc::new(data));
        w.map.name = "map0_s00".into();
        w.map.physics.reset();
        w.clock.delta_time = 136;
        w.clock.gravity = 0;
        w
    }

    /// The test chunk's place: x -40 metres, z 120 metres (grid place -1, 3), 1/256 metre.
    pub const CHUNK_X: i32 = -10240;
    pub const CHUNK_Z: i32 = 30720;

    /// A 10-metre chunk at the test place (5 x 5 cells of 2 metres): ground of kind 3 (grass) a metre up in rows 0 and
    /// 1, and beyond a rim along z = 4 metres (in the chunk) a ground 4 metres up (a wall to a walker), listed in rows
    /// 1 and 2.
    pub fn collision() -> Collision {
        let mut cells = Vec::new();
        for z in 0..5 {
            for _x in 0..5 {
                let surfaces = if z < 2 { vec![0] } else { vec![1] };
                let elements = if z == 1 || z == 2 { vec![0] } else { vec![] };
                cells.push(CollisionCell { elements: Numbers(elements), surfaces: Numbers(surfaces) });
            }
        }
        let flat = |height, ground| Surface { height, ground, ..Surface::default() };
        Collision {
            x: CHUNK_X,
            z: CHUNK_Z,
            corners: vec![Corner { x: 2560, y: -1024, z: 1024 }, Corner { x: 0, y: -1024, z: 1024 }],
            surfaces: vec![flat(-256, 3), Surface { slot: 1, ..flat(-1024, 3) }],
            edges: vec![Edge { dir_x: 4096, dir_z: 0, length: 2560, flag_bit: 0, corner0: 0, corner1: 1, surface0: Entry(Some(1)), surface1: Entry(None) }],
            posts: vec![],
            cell_size: 512,
            cells_x: 5,
            cells_z: 5,
            cells,
        }
    }

    /// A records folder of its own for a test.
    pub fn folder(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sh-chars-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The test chunk written to `dir` and read into `w`'s map through the file queue (Harry and the camera at x -35,
    /// z 122 metres).
    pub fn load_chunk(w: &mut World, s: &mut Services<'_>, dir: &Path) {
        let mut chunk = Chunk { file_x: -1, file_z: 3, cells: vec![Default::default(); 25], collision: collision(), ..Chunk::default() };
        engine::named::write_record(dir, "THRFF03", &mut chunk).unwrap();
        let mut index = Pictures3d::default();
        engine::named::write_record(dir, pictures3d::INDEX, &mut index).unwrap();
        crate::map::set_map(w, s, 0);
        w.harry.position = [-35 * 4096, 0, 122 * 4096];
        let camera = crate::maths::Transform { rotation: [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]], translation: w.harry.position.map(|p| p >> 4) };
        w.view.set_camera(camera);
        let mut frames = 0;
        while !crate::map::chunks_loaded(w, s) {
            s.loads.settle();
            w.files.update(s.loads, s.textures);
            w.files.new_frame();
            frames += 1;
            assert!(frames < 100_000, "the chunk is not loaded");
        }
    }

    /// An animation of two bones (bone 1 moved and turned by each keyframe) and 64 keyframes, bone 1 at x = the
    /// keyframe's number.
    pub fn anim() -> Anim {
        let keyframe = |n: u8| Keyframe { translations: vec![n, 0, 0], rotations: vec![127, 0, 0, 0, 127, 0, 0, 0, 127] };
        Anim {
            bone_count: 2,
            translated_bones: 1,
            rotated_bones: 1,
            active_bones: 0b10,
            scale_log2: 0,
            root_y_offset: 0,
            bones: vec![
                BindPose { parent: -1, rotation: -1, translation: -1, initial_translation: [0; 3] },
                BindPose { parent: 0, rotation: 0, translation: 0, initial_translation: [0; 3] },
            ],
            keyframes: (0..64).map(keyframe).collect(),
        }
    }

    /// Cheryl's kind's model with the test animation, its bones set up (no library: not drawn).
    pub fn cheryl_model(w: &mut World) {
        let anim = Arc::new(anim());
        let mut m = super::KindModel::default();
        m.kind = super::CHERYL;
        m.anim_file = Some(Arc::clone(&anim));
        crate::anim::init_bones(&anim, &mut m.bones);
        w.chars.models.kinds.push(m);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::testing::*;
    use super::*;
    use crate::anim::Duration;

    fn q(metres: i32) -> i32 {
        metres * 4096
    }

    /// The update (common.rs:576-624): an enemy past 40 metres from Harry goes (its place freed, its point no longer
    /// out); where the flashlight may be used one past 15 metres from Harry is hidden, one within shown; elsewhere by
    /// its distance from the camera. Each one left is unlocked.
    #[test]
    fn far_enemies_go_and_hide() {
        let mut w = world(data());
        w.chars.limit = 5;
        // Kind 10: an enemy map0_s00's table gives no update of its own (its grey children, kinds 7-9, run theirs).
        let enemy = |x: i32, point: i32| Character { kind: 10, used: true, spawn_point: point, health: 100, position: [x, 0, 0], ..Character::default() };
        w.chars.list = vec![enemy(q(41), 3), enemy(q(16), 4), enemy(q(14), 5)];
        w.chars.spawned = vec![false, false, false, true, true, true];
        w.environment.current.preset.flags = FLASHLIGHT_ALLOWED;
        with_services(Path::new("/nonexistent"), |s| update(&mut w, s));
        let c = &w.chars.list;
        assert_eq!((c[0].kind, c[0].used, w.chars.spawned[3]), (NONE, false, false));
        assert!(!c[1].anim.visible && c[1].anim.unlocked);
        assert!(c[2].anim.visible && c[2].anim.unlocked);
        // Without the flashlight's rule, by the camera at x 16 metres: the one there shown, one at x -4 (20 m) hidden.
        w.environment.current.preset.flags = 0;
        w.view.camera_world.translation = [q(16) >> 4, 0, 0];
        w.chars.list[1].anim.visible = false;
        w.chars.list[2].position[0] = q(-4);
        with_services(Path::new("/nonexistent"), |s| update(&mut w, s));
        assert!(w.chars.list[1].anim.visible);
        assert!(!w.chars.list[2].anim.visible);
        // A dead one goes from 24 metres outdoors.
        w.chars.list[1] = Character { health: -1, ..enemy(q(25), 4) };
        with_services(Path::new("/nonexistent"), |s| update(&mut w, s));
        assert_eq!(w.chars.list[1].kind, NONE);
    }

    /// Its damage marks it damaged; out of health and damaged, it dies; the flags clear when no damage comes.
    #[test]
    fn damaged_and_dead() {
        let mut c = Character { damage: 10, health: 0, ..Character::default() };
        update_damaged_flag(&mut c);
        die_if_killed(&mut c);
        assert_eq!(c.flags, DAMAGED | DEAD);
        c.damage = 0;
        update_damaged_flag(&mut c);
        assert_eq!(c.flags, DEAD);
    }

    /// The space lists the characters in their places, then Harry (his body the list's length), each with its rotation
    /// about Y as its heading.
    #[test]
    fn space_bodies_in_order() {
        let mut w = world(data());
        w.chars.list = vec![Character { kind: 28, rotation: [0, 512, 0], ..Character::default() }, Character::default()];
        w.harry.rotation[1] = 100;
        let bodies = with_space(&mut w, |_, space, _| space.bodies.iter().map(|b| (b.kind, b.harry, b.heading)).collect::<Vec<_>>());
        assert_eq!(bodies, [(28, false, 512), (0, false, 0), (1, true, 100)]);
    }

    /// The map's anim tables taken as the game plays them; written into as she walks, fresh when the map's file is
    /// read again.
    #[test]
    fn map_anims_fresh_each_read() {
        let mut w = world(data());
        load_map_anims(&mut w);
        assert_eq!(w.chars.map_anims.len(), 1);
        let walk = w.chars.map_anims[0][5];
        assert_eq!(walk, AnimInfo { playback: Playback::Loop, status: 5, link_status: 255, duration: Duration::Constant(122_880), start_keyframe: 6, end_keyframe: 32 });
        assert_eq!((w.chars.map_anims[0][0].playback, w.chars.map_anims[0][0].start_keyframe), (Playback::BlendLinear, -1));
        w.chars.map_anims[0][5].duration = Duration::Constant(7);
        load_map_anims(&mut w);
        assert_eq!(w.chars.map_anims[0][5], walk);
        w.map.name = "map9".into();
        load_map_anims(&mut w);
        assert!(w.chars.map_anims.is_empty());
    }
}
