// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Entering a map: a new game's save and world, the map's file read (its name, song, ambience and tables), and the
//! main loading screen's steps that bring the map in behind the loading screen and start play.
//!
//! The steps (the game state's step counter): a room change places Harry and goes straight to the chunks; any other
//! entry waits for the file queue, places Harry when he came from another map, asks for the map's characters, waits
//! again, sets the map's chunks up around Harry and waits for those in view, starts the map's song and ambience, and
//! after the state's first 60 frames enters the room or the map (the camera behind Harry, the characters around him,
//! Harry started over) with the arriving sound, then goes in game once the sound is idle. Every file is read at once
//! (decision LOADS), so each wait ends on the frame its record is in.
//!
//! Facts: the translation's world/enter.rs:97-264 (the steps), :299-367 (a room's and a map's entry, a new save),
//! :369-395 (the world for a session, the map's file), :428-445 (the map's chunks), core/play_states.rs:290-318 (Harry
//! placed at the arrival, the arriving sound, the transition's flags), actor/player/setup.rs:44-120 (a new game's Harry
//! and Harry built from the save), :149-170 (Harry started over in a map), screens/title.rs:350-356 (the new game).

use std::sync::Arc;

use engine::Services;

use crate::play::{
    CONTINUE, DEMO, LOAD_SAVE, MAP_CHANGE, NEW_GAME, ROOM_CHANGE, SESSION_LOADING, SESSION_NO_ENEMY_SPAWN, Save,
};
use crate::anim::AnimInfo;
use crate::environment::{Attachment, WorldLight};
use crate::input::demo;
use crate::saves::record::{self, ItemSlot};
use crate::{GameState, World, anim, camera, chars, effects, environment, events, harry, items, maps, sound, states};

use super::chunks;

/// No area change under way.
const NO_PROCESS: u32 = 0;

/// The transition's flags: the world goes on, no fade-in, no ambience set up.
const UNFREEZE_WORLD: u32 = 1;
const NO_FADE_IN: u32 = 2;
const NO_AMBIENT: u32 = 4;

/// The first map's file (VIN/MAP0_S00.BIN); map `m`'s is this plus `m`.
const FIRST_MAP_FILE: i32 = 1995;

/// The town's map kind (THR) and its extra chunk file at grid place (-1, 8).
const TOWN: i32 = 0;
const TOWN_EXTRA_CHUNK: i32 = 1127;
const TOWN_EXTRA_PLACE: (i32, i32) = (-1, 8);

/// The sound request that stops the sounds as a map starts loading.
const STOP_SOUNDS: i32 = 19;

/// The frames an area load that counts them (its sound pair 7, set by the area change) counts, and the two sounds it
/// then asks for.
const COUNTED_FRAMES: u8 = 20;
const COUNTED_SOUNDS: [i32; 2] = [1502, 1501];

/// The frames of the loading state before the room or map is entered (step 11).
const ENTER_FRAMES: i32 = 60;

/// The loading state's least frames a step.
const LEAST_FRAMES: i32 = 1;

/// The frames the title is left alone before a demo's start-up goes on, and the demos tried (the game's five) before
/// the turn is given up.
const DEMO_WAIT_FRAMES: i32 = 1200;
const DEMO_TRIES: i32 = 5;

/// The fade's status once entered with no fade-in: faded in (4), its white bit (8) kept.
const FADED_IN: i32 = 4;
const WHITE: i32 = 8;

/// The characters the map allows out at once as it is entered.
const ENTRY_LIMIT: usize = 5;

/// Full health, 4.12 (100).
const FULL_HEALTH: i32 = 100 << 12;

/// The limit of Harry's frozen time by difficulty (easy, normal, hard; 4.12 seconds 5, 2.5 and 1.8).
const FROZEN_LIMIT_EASY: i32 = 20480;
const FROZEN_LIMIT_NORMAL: i32 = 10240;
const FROZEN_LIMIT_HARD: i32 = 7372;

/// Harry's collision: his cylinder's radius and outer radius, his box's top and eyes, his collision state (a
/// character's).
const CYLINDER_RADIUS: i16 = 1228;
const OUTER_RADIUS: i16 = 942;
const BOX_TOP: i16 = -6553;
const BOX_EYES: i16 = -4505;
const COLLISION_CHARACTER: i8 = 3;

/// The walk a script gives Harry as a game starts: running forward.
const SCRIPT_RUN_FORWARD: u8 = 0;

/// The particles started afresh, and afresh taking the map's weather as their setting (particles.rs:530-617).
const PARTICLES_START: i32 = 0;
const PARTICLES_START_WITH_MAP: i32 = -1;

/// The particles' weather set leaving the light mode as it is.
const KEEP_LIGHT_MODE: u32 = 127;

/// A map message's last choice when none is made (text.rs:917-922).
const NO_CHOICE: i8 = -1;

/// The difficulties: easy and hard (normal 0 between them).
const EASY: i32 = -1;
const HARD: i32 = 1;

/// Map entry's own state from frame to frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entering {
    /// Harry's run cycle on the loading screen: its status set from his on the screen's first frame (Version 1 the
    /// same: reference/v1/native/src/world/enter.rs:540, 565).
    pub run_cycle: AnimInfo,
    /// The map or the room entered: what follows the entry's wait for the queue is still to come.
    pub entered: bool,
}

impl Default for Entering {
    fn default() -> Entering {
        Entering { run_cycle: super::loading_screen::RUN_CYCLE, entered: false }
    }
}

/// The area change's process, compared whole (the game compares the flags for equality).
fn process(w: &World) -> u32 {
    w.play.process_flags
}

/// The window's load hold's place (xnote.rs): the main loading screen with Harry running while it is drawn, outside the
/// attract demos.
pub(crate) fn load_hold_place(w: &World) -> bool {
    w.states.game_state == GameState::LoadScreen
        && w.play.loading_screen == super::loading_screen::HARRY_RUNNING
        && w.states.steps[0] < 10
        && process(w) != DEMO
        && !demo::playing(w)
}

/// The area change's transition flags while a room or map change is under way, else none
/// (play_states.rs:315-318).
pub(crate) fn transition_flags(w: &World) -> u32 {
    if w.play.process_flags & (ROOM_CHANGE | MAP_CHANGE) != 0 { w.play.transition_flags } else { 0 }
}

/// Harry put at the map point he arrives at (play_states.rs:297-303).
pub(super) fn place_harry_at_arrival(w: &mut World, s: &mut Services<'_>) {
    let point = w.play.arrival;
    events::place_harry(w, s, &point);
}

/// The area change's arriving sound: its sound pair's second (play_states.rs:308-311). The leaving sound is the
/// change's no longer: a cut from here on takes it.
pub(crate) fn play_arrival_sound(w: &mut World, s: &mut Services<'_>) {
    let sound = w.data.sound_pairs.get(w.play.sound_pair as usize).map_or(0, |p| p[1] as i32);
    sound::request(w, s, sound);
    w.sound.requests.leaving_sound = 0;
}

/// Map `map`'s file read, at once: its name (its file's name in the file table, in lower case), the map's own state at
/// the values its file holds, its song and ambience as the running map's, its characters' anim tables fresh; then what
/// every start of a map's read does (`start_map_read`).
pub fn load_map(w: &mut World, s: &mut Services<'_>, map: i32) {
    take_over_map(w, map);
    start_map_read(w, s, map);
}

/// What the original does as it starts reading map `map` (Version 1 the same: reference/v1/native/src/world/enter.rs:
/// 429-438), for a new game, a save loaded or continued and a map change alike: Harry's keyframe set for it asked for;
/// a new game, a save loaded, a continue or a demo puts the weapon of Harry's last attack back in his hand; and his
/// hands' meshes set for the weapon he holds (`harry::attach_weapon`), so the loading screen's Harry runs with it. The
/// map's own file is our record, read once by the converter; the café's glass, while the window is whole, and the map's
/// effects' pictures are asked where the game asks them (the crash's shards, `effects::map_fx`).
pub(crate) fn start_map_read(w: &mut World, s: &mut Services<'_>, map: i32) {
    if map == CAFE_MAP && !w.save.story_flag(GLASS_BROKEN) {
        crate::effects::glass::read_picture(w, s);
    }
    effects::map_fx::read_pictures(w, s, map);
    harry::read_map_keyframes(w, s, map);
    if w.play.process_flags & (NEW_GAME | LOAD_SAVE | CONTINUE | DEMO) != 0 {
        items::held::hold_last_weapon(&mut w.items);
    }
    harry::attach_weapon(w, w.items.weapon.attack as i32);
}

/// The café's map and the story flag of its window broken (the shards' picture is not read after it).
const CAFE_MAP: i32 = 1;
const GLASS_BROKEN: i32 = 47;

/// Map `map` in place of the running one: its name (its file's name in the file table, in lower case), the map's own
/// state and its snow's and rain's values at the values its file holds, its song and ambience as the running map's, its
/// characters' anim tables fresh.
/// A map change starts the map's read at the change itself (`start_map_read`, as the original asks for the map's files
/// there: Version 1's load_area, reference/v1/native/src/core/play_states.rs:258-261) and takes the new map over on the loading screen's first
/// step, the leaving map having run to the end of the change's tick.
fn take_over_map(w: &mut World, map: i32) {
    let file = usize::try_from(FIRST_MAP_FILE.wrapping_add(map)).ok().and_then(|n| w.data.files.get(n));
    w.map.name = file.map(|f| f.name.to_lowercase()).unwrap_or_default();
    maps::start_state(w);
    w.effects.particles.take_new_map();
    w.weather.take_new_map();
    let data = Arc::clone(&w.data);
    if let Some(m) = data.maps.map(&w.map.name) {
        w.sound.requests.map_song = m.song as i32;
        w.sound.requests.map_ambience = m.ambience as i32;
    }
    chars::load_map_anims(w);
}

/// A new save for map `map` at the title's chosen difficulty entry `chosen` (0 easy, 1 normal, 2 hard): the save made
/// new (every value clear, no story flag set), its map, the old town's paper map, the difficulty (the entry less 1, held
/// to easy..hard), every enemy of every map alive, and Harry as a new game has him (enter.rs:347-360, setup.rs:44-65):
/// the new game's inventory slots in use, every slot empty, full health (in the save and in Harry), nothing in hand,
/// no health stored, no play time, distance or item picked up, no game cleared, no 290-hour lap.
pub fn new_save(w: &mut World, map: i32, chosen: i32) {
    w.save = Save::default();
    w.chars.on_harry.switched_off_in_item_screen = false;
    w.save.map = map;
    let difficulty = (chosen - 1).clamp(EASY, HARD);
    w.save.paper_map = 1;
    w.save.difficulty = difficulty;
    w.save.enemy_states = vec![record::ALL_ALIVE; record::MAPS];
    w.save.slots_used = record::NEW_GAME_SLOTS;
    w.save.items = vec![ItemSlot::default(); record::INVENTORY_SLOTS];
    w.save.health = FULL_HEALTH;
    w.harry.health = FULL_HEALTH;
}

/// The world set up for a session (enter.rs:369-387): the world (enter.rs:416-425: the light at a session's start, the
/// chunks' state for a session, the collision reset, the light on Harry's chest at full strength, no world objects), no
/// character model but Harry's, nothing in his hand and nothing hidden there (Version 1's free_held_item: the last
/// session's item and a script's hiding of it gone; the session's start puts its weapon back), Harry's model asked for and set up and his bones from his animation file, the
/// flashlight as the save has it, and Harry built from the save.
pub fn init_world(w: &mut World, s: &mut Services<'_>) {
    w.map.entering = Entering::default();
    w.light = WorldLight::start(&w.data.tables3d.light.fog_curve);
    // The lens flare with it: on again, not placed, at no strength.
    w.environment.flare_off = false;
    w.effects.flare.reset();
    chunks::init_chunks(w, s);
    w.map.physics.reset();
    w.environment.attachment = Attachment::on_chest();
    w.map.objects.frame.clear();
    chars::free_models(w, s);
    items::held::free(w);
    chars::load_model(w, s, chars::HARRY);
    chars::finish_loads(w, s);
    if let Some(file) = w.chars.models.kind(chars::HARRY).and_then(|m| m.anim_file.clone()) {
        anim::init_bones(&file, &mut w.harry.bones);
    }
    let World { environment, save, .. } = w;
    if save.item_toggles & crate::environment::FLASHLIGHT_OFF != 0 {
        environment.flashlight_off(&mut save.item_toggles);
    } else {
        environment.flashlight_on(&mut save.item_toggles);
    }
    start_harry(w);
}

/// Harry built from the save as a game starts or loads (setup.rs:72-120): his saved place, heading and health,
/// the match put down, both his bodies' animations moving on and drawn, his collision, his weapon taken from the save
/// (and not aiming), the grab's presses, a script's walk running forward, his controls handed back, the difficulty's
/// limit of his frozen time, no map keyframe set held, the inventory's slots in use held to 8..40 and his health to
/// 1..100.
fn start_harry(w: &mut World) {
    let place = w.save.harry;
    let h = &mut w.harry;
    h.position[0] = place.x;
    h.position[2] = place.z;
    h.rotation[1] = place.heading as i16;
    h.health = w.save.health;
    h.shape.radius = CYLINDER_RADIUS;
    h.shape.outer_radius = OUTER_RADIUS;
    h.match_lit = false;
    for anim in [&mut h.anim, &mut h.upper.anim] {
        anim.unlocked = true;
        anim.visible = true;
    }
    h.shape.state = COLLISION_CHARACTER;
    harry::take_weapon_from_save(w);
    let h = &mut w.harry;
    h.grab_release_time = 0;
    h.cutscene_walk = SCRIPT_RUN_FORWARD;
    h.control_disabled = false;
    match w.save.difficulty {
        -1 => h.frozen_limit = FROZEN_LIMIT_EASY,
        0 => h.frozen_limit = FROZEN_LIMIT_NORMAL,
        1 => h.frozen_limit = FROZEN_LIMIT_HARD,
        _ => {}
    }
    h.keyframes.held = None;
    let slots = record::INVENTORY_SLOTS as u8;
    w.save.slots_used = w.save.slots_used.clamp(slots / 5, slots);
    let h = &mut w.harry;
    h.health = h.health.clamp(1, FULL_HEALTH);
}

/// Harry started over as a map is entered (setup.rs:149-170): the map's animations copied into his table, his
/// exhaustion, collision box and cylinder back to their defaults, his states cleared.
fn start_harry_in_map(w: &mut World, s: &mut Services<'_>) {
    harry::enter_map_anims(w);
    let h = &mut w.harry;
    h.exhaustion = 0;
    let shape = &mut h.shape;
    shape.top = BOX_TOP;
    shape.bottom = 0;
    shape.eyes = BOX_EYES;
    shape.cylinder_z = 0;
    shape.cylinder_x = 0;
    shape.box_z = 0;
    shape.box_x = 0;
    shape.radius = CYLINDER_RADIUS;
    shape.outer_radius = OUTER_RADIUS;
    harry::reset_state(w, s);
}

/// The loading state each frame (enter.rs:97-116): the loading screen, the next step of loading; an area load whose
/// sound pair counts its frames asks for its two sounds once 20 have passed.
pub(super) fn enter_step(w: &mut World, s: &mut Services<'_>) {
    super::loading_screen::draw(w, s);
    start_up(w, s);
    if w.play.session_flags & SESSION_LOADING != 0 {
        w.play.area_loads = w.play.area_loads.wrapping_add(1);
        if w.play.area_loads > COUNTED_FRAMES {
            w.play.session_flags &= !SESSION_LOADING;
            for sound in COUNTED_SOUNDS {
                sound::request(w, s, sound);
            }
        }
    }
}

/// The game state's step `step`, its time and the steps under it from 0.
fn set_step(w: &mut World, step: i32) {
    w.states.steps = [step, 0, 0];
    w.states.step_time = 0;
}

/// The steps of loading a map (enter.rs:118-256): steps 5 and 7 go on into the next in the same frame. The title runs
/// them too while a demo is due (the area change a demo: Version 1's world/enter.rs:171-205): step 1 waits for the
/// title to be left alone, then takes the demo's save as the game's, sets the world up and reads its map; step 2
/// reads the demo's play; step 10 starts the demo.
pub(crate) fn start_up(w: &mut World, s: &mut Services<'_>) {
    let mut step = w.states.steps[0];
    match step {
        0 => {
            w.clock.min_frames = LEAST_FRAMES;
            // A map change: the new map takes over (its files asked for by play_states.rs's load_area; the leaving
            // map ran to the end of that tick).
            if process(w) == MAP_CHANGE {
                let map = w.save.map;
                take_over_map(w, map);
            }
            if process(w) == ROOM_CHANGE {
                place_harry_at_arrival(w, s);
                w.states.steps[0] = 7;
            } else if process(w) == DEMO {
                w.demo.tries = 0;
                w.states.steps[0] = 1;
                w.states.step_time = 1;
            } else {
                w.states.steps[0] = 3;
            }
            sound::request(w, s, STOP_SOUNDS);
            return;
        }
        1 => {
            if w.states.step_time > DEMO_WAIT_FRAMES && w.files.length() == 0 && sound::idle(w) {
                if demo::take_save(w, s) {
                    init_world(w, s);
                    let map = w.save.map;
                    load_map(w, s, map);
                    set_step(w, 2);
                    return;
                }
                // A demo that cannot play (ours: its records are not there; the original's test was the console's
                // memory, left out) is passed over; once every demo of the list was tried, the title counts the turn.
                demo::next_demo(w, 1);
                demo::load_state(w, s);
                w.demo.tries += 1;
                if w.demo.tries >= DEMO_TRIES {
                    w.demo.tries = 0;
                    w.states.step_time = 0;
                }
            }
            return;
        }
        2 => {
            if w.files.length() == 0 && sound::idle(w) {
                demo::load_play(w, s);
                set_step(w, 3);
            }
            return;
        }
        3 => {
            if w.files.length() == 0 {
                w.states.steps[0] = 4;
            }
            return;
        }
        4 => {
            if process(w) == MAP_CHANGE {
                place_harry_at_arrival(w, s);
            } else if process(w) == LOAD_SAVE || process(w) == CONTINUE {
                w.play.loading_screen = super::loading_screen::HARRY_RUNNING;
            }
            w.states.steps[0] += 1;
            return;
        }
        5 => {
            chars::load_map_characters(w, s);
            w.states.steps[0] += 1;
            step = 6;
        }
        _ => {}
    }
    match step {
        6 => {
            if w.files.length() == 0 {
                w.states.steps[0] += 1;
            }
            return;
        }
        7 => {
            if transition_flags(w) & UNFREEZE_WORLD != 0 {
                chunks::reset_map(w, s);
            }
            let [x, _, z] = w.harry.position;
            set_up_map(w, s, x, z);
            if process(w) == MAP_CHANGE {
                sound::requests::stop_radio(w, s);
            }
            w.states.steps[0] += 1;
            step = 8;
        }
        8..=12 => {}
        _ => return,
    }
    match step {
        8 => {
            if chunks::choose_chunks_and_check(w, s) {
                states::next_game_step(w);
            }
        }
        9 => {
            if sound::requests::start_map_song(w, s) == 0 {
                w.states.game_state = GameState::LoadScreen;
                states::next_game_step(w);
            }
        }
        10 => {
            if process(w) == DEMO && !demo::playing(w) {
                demo::start(w, s);
            }
            if transition_flags(w) & NO_AMBIENT != 0 || sound::ambience::start(w, s) == 0 {
                states::next_game_step(w);
            }
        }
        11 => {
            if w.states.state_time >= ENTER_FRAMES {
                let room = process(w) == ROOM_CHANGE;
                if !w.map.entering.entered {
                    w.map.entering.entered = true;
                    if room {
                        enter_room(w, s);
                    } else {
                        enter_map(w, s);
                    }
                }
                // Entering a map waits for the file queue to empty (the common items' picture read), then reads the
                // map's items' pictures.
                if !room {
                    if !crate::frame::wait_for_loads(w, s) {
                        return;
                    }
                    let map = w.save.map;
                    crate::items::files::read_map_item_pictures(w, s, map);
                }
                if matches!(process(w), NO_PROCESS | ROOM_CHANGE | MAP_CHANGE) {
                    play_arrival_sound(w, s);
                }
                w.states.steps[0] += 1;
            }
        }
        12 => {
            if sound::idle(w) {
                states::set_game_state(w, GameState::InGame);
                w.map.entering = Entering::default();
                if transition_flags(w) & NO_FADE_IN != 0 {
                    w.states.steps[0] = 1;
                    w.fade.status = FADED_IN | w.fade.status & WHITE;
                }
            }
        }
        _ => {}
    }
}

/// The map's world around (`x`, `z`) (enter.rs:428-445): its kind's chunks (in the town the extra chunk at (-1, 8)),
/// read around that point.
fn set_up_map(w: &mut World, s: &mut Services<'_>, x: i32, z: i32) {
    let kind = w.data.maps.map(&w.map.name).map_or(-1, |m| m.kind);
    if let Ok(k) = usize::try_from(kind) {
        chunks::set_map(w, s, k);
    }
    if let Some((file, x, z)) = extra_chunk(kind) {
        chunks::set_grid_file(w, s, file, x, z);
    }
    chunks::keep_loaded(w, s, x, z, x, z);
}

/// The grid file a map kind `kind` puts at a place of its own as it is set up (the town's extra chunk), with that
/// place (`set_up_map`'s; the grounding's listing reads it too, map/placements.rs).
pub(super) fn extra_chunk(kind: i32) -> Option<(i32, i32, i32)> {
    (kind == TOWN).then_some((TOWN_EXTRA_CHUNK, TOWN_EXTRA_PLACE.0, TOWN_EXTRA_PLACE.1))
}

/// No characters out (enter.rs:288-297).
fn clear_characters(w: &mut World) {
    chars::clear(w);
}

/// The room's characters around Harry at the save's difficulty, unless enemies may not appear (enter.rs:311, :334):
/// first the radio's channels reset and the map's spawn event (common.rs:509-515), then the map's spawn points.
fn spawn_around_harry(w: &mut World, s: &mut Services<'_>) {
    sound::radio::reset(w);
    maps::spawn_npcs(w, s);
    let no_enemy_spawn = w.play.session_flags & SESSION_NO_ENEMY_SPAWN != 0;
    let difficulty = w.save.difficulty;
    chars::spawn_nearby(w, false, difficulty, no_enemy_spawn);
}

/// Entering a room of the same map (enter.rs:299-314): the camera behind Harry, the blood cleared, the particles
/// started again at the weather the map's code asked once it has settled, the room's characters, Harry on the ground.
fn enter_room(w: &mut World, s: &mut Services<'_>) {
    camera::warp_behind_harry(w, s);
    effects::blood::clear(w);
    if w.weather.settled {
        let setting = w.weather.map_setting;
        maps::particle_weather(w, setting, KEEP_LIGHT_MODE);
        maps::run_particles(w, s, PARTICLES_START);
    }
    clear_characters(w);
    spawn_around_harry(w, s);
    events::put_harry_on_ground(w, s);
}

/// The map's environment (enter.rs:403-408): its light presets, then the particles' weather and light mode from its
/// record.
fn set_environment(w: &mut World, _s: &mut Services<'_>) {
    environment::set_map_presets(w);
    let (weather, light_kind) = w.data.maps.map(&w.map.name).map_or((0, 0), |m| (m.weather, m.light_kind));
    maps::particle_weather(w, weather, light_kind as u32);
}

/// Entering a map (enter.rs:316-345): the camera started and behind Harry, the map's environment, the characters'
/// models set up, the light on his chest, the particles started with the map's weather, no characters out and the
/// map's limit of them, the blood reset and the map's world objects set up, no message choice made, Harry started
/// over in the map, the room's characters, Harry on the ground, his weapon equipped, the common items' picture read
/// (unless it is; the wait for the queue and the map's items' pictures follow, `start_up`).
fn enter_map(w: &mut World, s: &mut Services<'_>) {
    camera::start_harry_in_map(w, s);
    camera::warp_behind_harry(w, s);
    set_environment(w, s);
    chars::finish_loads(w, s);
    w.environment.attachment = Attachment::on_chest();
    maps::run_particles(w, s, PARTICLES_START_WITH_MAP);
    clear_characters(w);
    w.chars.limit = ENTRY_LIMIT;
    effects::blood::reset(w);
    maps::init_world_objects(w, s);
    w.events.message.choice_last = NO_CHOICE;
    start_harry_in_map(w, s);
    spawn_around_harry(w, s);
    events::put_harry_on_ground(w, s);
    harry::equip(w, s);
    crate::items::files::read_common_picture(w, s);
}

/// The title's new game (title.rs:352-356): a new save on map 0 at the chosen difficulty, the world for a session, the
/// process a new game, map 0's file read.
pub fn start_new_game(w: &mut World, s: &mut Services<'_>, chosen: i32) {
    new_save(w, 0, chosen);
    init_world(w, s);
    w.play.process_flags = NEW_GAME;
    load_map(w, s, 0);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::with_services;
    use crate::play::Point;
    use crate::records::maps::{CharacterAnim, Map};
    use crate::records::tables3d::{Preset, PresetPair};
    use crate::{GameData, World};

    /// Data with map0_s00 as its file and record: song 3 and ambience 2, light kind 1 and weather 2 (map0_s00's header),
    /// and Harry's map table of two entries; 21 light presets (each its number as its darkness) and the game's pairs
    /// (the first preset 1 twice).
    fn data() -> GameData {
        let mut d = GameData { sine: crate::chars::testing::sine(), ..GameData::default() };
        let light = &mut d.tables3d.light;
        light.presets = (0..21).map(|i| Preset { darkness: i as u8, fog_mode: 2, ..Preset::default() }).collect();
        light.preset_pairs = [(1, 1), (2, 2), (6, 3)].map(|(off, on)| PresetPair { off, on }).to_vec();
        light.fog_curve = [0, 0, 38, 76, 94, 112, 133, 153, 176, 189, 209, 220, 230, 240, 245, 250, 255];
        d.files = vec![Default::default(); 2074];
        (d.files[1995].folder, d.files[1995].name) = ("VIN".into(), "MAP0_S00".into());
        (d.files[60].folder, d.files[60].name) = ("ANIM".into(), "HB_M0S00".into());
        let anim = |status, start_keyframe, end_keyframe| CharacterAnim {
            playback: CharacterAnim::LOOP,
            status,
            link_status: 255,
            variable: false,
            duration: 61_440,
            start_keyframe,
            end_keyframe,
        };
        let map = Map {
            name: "map0_s00".into(),
            song: 3,
            ambience: 2,
            harry_anims: vec![anim(76, 0, 10), anim(77, 11, 20)],
            light_kind: 1,
            weather: 2,
            ..Map::default()
        };
        d.maps.maps.push(map);
        d.sound_pairs = vec![[1280, 1280], [1309, 1310]];
        d
    }

    fn world() -> World {
        World::new(Arc::new(data()))
    }

    /// One loading frame's steps (the screen not drawn).
    fn step(w: &mut World, s: &mut Services<'_>) {
        start_up(w, s);
        w.states.state_time += 1;
        w.states.step_time += 1;
    }

    /// The map's file read: map0_s00 named in lower case, its own state made (its event functions run from it), its
    /// song 3 and ambience 2 the running map's, Harry's keyframe set for map 0 (HB_M0S00) asked for.
    #[test]
    fn load_map_reads_map0_s00() {
        let mut w = world();
        assert!(matches!(w.maps, maps::MapState::None));
        with_services(Path::new("/nonexistent"), |s| load_map(&mut w, s, 0));
        assert_eq!(w.map.name, "map0_s00");
        assert!(matches!(w.maps, maps::MapState::Map0S00(_)), "the map's own state made");
        assert_eq!((w.sound.requests.map_song, w.sound.requests.map_ambience), (3, 2));
        assert_eq!((w.harry.keyframes.held, w.files.asked), (Some(0), 1));
    }

    /// Starting a map's read puts Harry's hands' meshes as his weapon has them, as the original does for every map
    /// read (a map change too), so the loading screen's Harry runs with it: a melee weapon (attack 0) in the left hand
    /// (the melee variant's part 20, the left hand's 18); the handgun (32) in the right (the gun's 21, the right hand's
    /// 17); none, the right hand empty (19 and 17). A loaded save's last weapon is put back in hand first.
    #[test]
    fn a_map_read_puts_harrys_weapon_in_his_hand() {
        let mut w = world();
        let mut model = chars::KindModel::default();
        model.kind = chars::HARRY;
        model.skeleton.init(23);
        w.chars.models.kinds.push(model);
        let shown = |w: &World| -> Vec<usize> {
            let nodes = &w.chars.models.kind(chars::HARRY).unwrap().skeleton.nodes;
            (17..23).filter(|&n| !nodes[n].hidden).collect()
        };
        w.play.process_flags = MAP_CHANGE;
        with_services(Path::new("/nonexistent"), |s| {
            w.items.weapon.attack = 0;
            start_map_read(&mut w, s, 0);
            assert_eq!(shown(&w), [18, 20]);
            w.items.weapon.attack = 32;
            start_map_read(&mut w, s, 0);
            assert_eq!(shown(&w), [17, 21]);
            w.items.weapon.attack = -1;
            start_map_read(&mut w, s, 0);
            assert_eq!(shown(&w), [17, 19]);
            w.play.process_flags = LOAD_SAVE;
            w.items.weapon.attack = 32;
            load_map(&mut w, s, 0);
            assert_eq!((w.items.held.item, shown(&w)), (160, vec![17, 21]));
        });
    }

    /// A map change's map takes over on the loading screen's first step (the save's map; its files were asked for
    /// by the map change, none here), then the loading waits for its files.
    #[test]
    fn a_map_change_takes_its_map_over_on_the_loading_screen() {
        let mut w = world();
        w.play.process_flags = MAP_CHANGE;
        w.save.map = 0;
        with_services(Path::new("/nonexistent"), |s| step(&mut w, s));
        assert_eq!((w.map.name.as_str(), w.states.steps[0]), ("map0_s00", 3));
        assert!(matches!(w.maps, maps::MapState::Map0S00(_)));
        assert_eq!((w.harry.keyframes.held, w.files.asked), (None, 0));
    }

    /// The title's hard (entry 2) makes difficulty 1, easy (entry 0) -1; a new save has the old town's paper map, its
    /// map, nothing else kept, Harry at full health, 8 slots in use and all empty, every enemy alive.
    #[test]
    fn new_saves() {
        let mut w = world();
        w.save.story_flags = vec![true; 4];
        w.save.item_toggles = 2;
        new_save(&mut w, 0, 2);
        assert_eq!((w.save.difficulty, w.save.paper_map, w.save.map), (1, 1, 0));
        assert!(w.save.story_flags.is_empty());
        assert_eq!((w.save.item_toggles, w.save.harry.x, w.save.harry.z), (0, 0, 0));
        assert_eq!((w.harry.health, w.save.health), (100 << 12, 100 << 12));
        assert_eq!((w.save.slots_used, w.save.equipped_weapon), (8, 0));
        assert!(w.save.items.len() == 40 && w.save.items.iter().all(|s| (s.item, s.count) == (255, 0)));
        assert!(w.save.enemy_states.len() == 45 && w.save.enemy_states.iter().all(|&e| e == u32::MAX));
        assert_eq!((w.save.play_time, w.save.stats.items_picked_up, w.save.stats.games_cleared), (0, 0, 0));
        new_save(&mut w, 0, 0);
        assert_eq!(w.save.difficulty, -1);
        new_save(&mut w, 0, 1);
        assert_eq!(w.save.difficulty, 0);
    }

    /// Harry built from the save sets his frozen time's limit by the difficulty (7372 hard, 20480 easy, 10240 normal),
    /// clears the match and hands his controls back, holds his health to 1..100, and lets both his bodies' animations
    /// move on and be drawn.
    #[test]
    fn harry_from_the_save() {
        for (difficulty, limit) in [(1, 7372), (-1, 20480), (0, 10240)] {
            let mut w = world();
            w.save.difficulty = difficulty;
            (w.harry.match_lit, w.harry.control_disabled, w.harry.health) = (true, true, 0);
            w.save.harry.x = 5;
            start_harry(&mut w);
            assert_eq!(w.harry.frozen_limit, limit);
            assert!(!w.harry.match_lit && !w.harry.control_disabled);
            assert_eq!((w.harry.health, w.harry.position[0]), (1, 5));
            let (lower, upper) = (&w.harry.anim, &w.harry.upper.anim);
            assert!(lower.unlocked && lower.visible && upper.unlocked && upper.visible);
        }
        let mut w = world();
        w.save.difficulty = 7;
        w.harry.frozen_limit = 99;
        start_harry(&mut w);
        assert_eq!(w.harry.frozen_limit, 99);
    }

    /// The new game from the title: a new save, the process a new game, map0_s00's file read.
    #[test]
    fn the_title_starts_a_new_game() {
        let mut w = world();
        with_services(Path::new("/nonexistent"), |s| start_new_game(&mut w, s, 2));
        assert_eq!((w.play.process_flags, w.save.difficulty, w.save.paper_map), (NEW_GAME, 1, 1));
        assert_eq!(w.map.name, "map0_s00");
        assert_eq!(w.harry.health, 100 << 12);
    }

    /// Entering the map fills Harry's map table from map0_s00's record from status 76.
    #[test]
    fn entering_fills_harrys_map_table() {
        let mut w = world();
        w.map.name = "map0_s00".into();
        crate::chars::testing::with_services(std::path::Path::new("/nonexistent"), |s| start_harry_in_map(&mut w, s));
        let info = harry::anim_info(&w.harry, 77).unwrap();
        assert_eq!((info.status, info.start_keyframe, info.end_keyframe), (77, 11, 20));
        assert!(harry::anim_info(&w.harry, 78).is_none());
    }

    /// A new game's steps in order, files read at once: step 0 to 3 (the sounds stopped), 3 to 4 with the queue empty,
    /// 4 to 5 (Harry not placed), 5 into 6 (the characters asked) and on to 7 in one frame, 7 into 8 (the chunks set up)
    /// and on to 9 in one frame, and the state's first 60 frames before step 11 enters the map.
    #[test]
    fn the_steps_in_order() {
        let mut w = world();
        w.map.name = "map0_s00".into();
        w.play.process_flags = NEW_GAME;
        w.states.game_state = GameState::LoadScreen;
        w.harry.position = [7, 0, 9];
        with_services(Path::new("/nonexistent"), |s| {
            step(&mut w, s);
            assert_eq!((w.states.steps[0], w.clock.min_frames), (3, 1));
            step(&mut w, s);
            assert_eq!(w.states.steps[0], 4);
            step(&mut w, s);
            assert_eq!((w.states.steps[0], w.harry.position), (5, [7, 0, 9]));
            // From 5 it goes on into 6 in the same frame, whose queue is empty: 7.
            step(&mut w, s);
            assert_eq!(w.states.steps[0], 7);
            // From 7 it goes on into 8 in the same frame, whose chunks in view are in (the map has none): 9.
            step(&mut w, s);
            assert_eq!(w.states.steps[0], 9);
            // Step 11 waits for the state's 60th frame.
            w.states.steps[0] = 11;
            w.states.state_time = 59;
            step(&mut w, s);
            assert_eq!(w.states.steps[0], 11);
            // The map's entry (the common items' picture asked), then its wait for the queue until it is read; then
            // the second items' picture asked and on to 12.
            let mut frames = 0;
            while w.states.steps[0] == 11 {
                s.loads.settle();
                crate::files::new_frame(&mut w);
                step(&mut w, s);
                frames += 1;
                assert!(frames < 10, "still waiting for the queue");
            }
            assert!(frames >= 3, "held for the queue's wait");
            assert_eq!(w.states.steps[0], 12);
            assert_eq!(w.items.files_read, 0x81, "the common and the second items' pictures read");
        });
    }

    /// A room change places Harry at the arrival and goes straight to the chunks' setup (7); a map change places him
    /// at 4. The arrival with a relative point is the event's target plus Harry's offset from the door, placed as is.
    #[test]
    fn arrivals() {
        let mut w = world();
        w.play.process_flags = ROOM_CHANGE;
        w.play.arrival = Point { x: 4096, z: 8192, heading: 64, loading_screen: 1, ..Point::default() };
        with_services(Path::new("/nonexistent"), |s| step(&mut w, s));
        assert_eq!((w.states.steps[0], w.harry.position), (7, [4096, 0, 8192]));
        assert_eq!((w.harry.rotation[1], w.play.loading_screen), (1024, 1));

        let mut w = world();
        w.play.process_flags = MAP_CHANGE;
        w.play.arrival = Point { x: -100, z: 200, ..Point::default() };
        w.states.steps[0] = 4;
        with_services(Path::new("/nonexistent"), |s| step(&mut w, s));
        assert_eq!((w.states.steps[0], w.harry.position), (5, [-100, 0, 200]));
    }

    /// The arriving sound is the sound pair's second (pair 1: the door's close, 1310), and the leaving sound is the
    /// change's no longer; the transition's flags hold only while a room or map change is under way.
    #[test]
    fn arrival_sound_and_transition_flags() {
        let mut w = world();
        w.play.sound_pair = 1;
        w.sound.requests.leaving_sound = 1309;
        w.play.transition_flags = NO_FADE_IN;
        w.play.process_flags = NEW_GAME;
        assert_eq!(transition_flags(&w), 0);
        w.play.process_flags = MAP_CHANGE;
        assert_eq!(transition_flags(&w), NO_FADE_IN);
        assert_eq!(w.data.sound_pairs[w.play.sound_pair as usize][1], 1310);
        with_services(Path::new("/nonexistent"), |s| play_arrival_sound(&mut w, s));
        assert_eq!(w.sound.requests.leaving_sound, 0);
    }

    /// An area load with the counted sound pair asks for its two sounds after 20 frames and stops counting.
    #[test]
    fn counted_area_load() {
        let mut w = world();
        w.play.session_flags = SESSION_LOADING;
        w.play.area_loads = 0;
        w.states.steps[0] = 3;
        with_services(Path::new("/nonexistent"), |s| {
            for _ in 0..20 {
                enter_step(&mut w, s);
            }
            assert_eq!((w.play.area_loads, w.play.session_flags & SESSION_LOADING), (20, SESSION_LOADING));
            enter_step(&mut w, s);
            assert_eq!((w.play.area_loads, w.play.session_flags & SESSION_LOADING), (21, 0));
        });
    }

    /// The world for a session (decision WORLDINIT): the map's collision on with no triggers near, the light at a
    /// session's start (no fog, white, 32 to 34 metres), the light on Harry's chest at full strength (4096), no world
    /// objects, and the last session's item in hand (the café's handgun, hidden) let go.
    #[test]
    fn init_world_sets_up_the_world() {
        let mut w = world();
        w.map.physics.flags = 0;
        w.map.physics.nearby.push(Default::default());
        w.map.objects.frame.push(Default::default());
        w.light.fog.on = true;
        w.light.ambient = 7;
        items::held::hold(&mut w.items, 160);
        items::held::show(&mut w, false);
        with_services(Path::new("/nonexistent"), |s| init_world(&mut w, s));
        assert_eq!(w.items.held, items::held::Held::default(), "nothing in hand, nothing hidden");
        assert_eq!(w.map.physics.flags, crate::physics::FLAG_MAP);
        assert!(w.map.physics.nearby.is_empty());
        let fog = &w.light.fog;
        assert_eq!((fog.on, fog.near, fog.far), (false, 32 * 256, 34 * 256));
        assert_eq!(w.light, WorldLight::start(&w.data.tables3d.light.fog_curve));
        assert_eq!((&w.environment.attachment, w.environment.attachment.strength), (&Attachment::on_chest(), 4096));
        assert!(w.map.objects.frame.is_empty());
    }

    /// map0_s00's entry (decisions LIGHTFRAME, PARTICLESRUN, ENTERCALLS): light kind 1 outdoors applies the first pair
    /// (preset 1 twice) at once, the light on Harry's chest; the weather 2 (full snow, calm) with light mode 1, the
    /// particles started with the map's setting 2 and settled; the message's last choice -1.
    #[test]
    fn entering_map0_s00() {
        let mut w = world();
        w.map.name = "map0_s00".into();
        w.harry.bones.fit(18);
        w.events.message.choice_last = 3;
        w.environment.attachment = Attachment::for_loading_screen();
        with_services(Path::new("/nonexistent"), |s| enter_map(&mut w, s));
        let env = &w.environment;
        assert_eq!((env.chosen[0].preset.darkness, env.chosen[1].preset.darkness), (1, 1));
        assert_eq!((env.transition, env.no_flashlight), (None, true));
        assert_eq!(env.attachment, Attachment::on_chest());
        assert_eq!((w.effects.particles.asked, w.effects.particles.light_mode), (2, 1));
        assert!(w.weather.snowing);
        assert_eq!((w.weather.map_setting, w.weather.setting, w.weather.settled), (2, 2, true));
        assert_eq!(w.events.message.choice_last, -1);
    }

    /// A room's entry starts the particles again only with the weather settled: then at the setting the map's code
    /// asked, the light mode kept.
    #[test]
    fn entering_a_room_restarts_the_particles_once_settled() {
        let mut w = world();
        w.map.name = "map0_s00".into();
        w.effects.particles.light_mode = 1;
        w.weather.settled = false;
        w.weather.map_setting = 2;
        with_services(Path::new("/nonexistent"), |s| enter_room(&mut w, s));
        assert_eq!(w.effects.particles.asked, 0);
        w.weather.settled = true;
        with_services(Path::new("/nonexistent"), |s| enter_room(&mut w, s));
        assert_eq!((w.effects.particles.asked, w.effects.particles.light_mode), (2, 1));
        assert!(w.weather.snowing && w.weather.settled);
    }

    /// A room's entry (effects.rs:423-439, decision BLOOD (4)): the blood's and the other short effects' slots freed (a
    /// drop's, a pool's, kinds 3, 15-17, 20-22), any other kind kept, every pool none.
    #[test]
    fn entering_a_room_clears_the_blood() {
        use crate::effects::blood::Slot;
        let mut w = world();
        w.map.name = "map0_s00".into();
        let kinds = [1, 2, 3, 4, 15, 16, 17, 18, 20, 21, 22, 23];
        w.effects.slots.list = kinds
            .iter()
            .map(|&kind| match kind {
                1 => Slot::Drop(Default::default()),
                2 => Slot::Pool(Default::default()),
                kind => Slot::Other(kind),
            })
            .collect();
        w.effects.blood.pools = vec![1, 5, -1, 0];
        w.effects.slots.next = 7;
        with_services(Path::new("/nonexistent"), |s| enter_room(&mut w, s));
        let left: Vec<u8> = w.effects.slots.list.iter().map(Slot::kind).collect();
        assert_eq!(left, [0, 0, 0, 4, 0, 0, 0, 18, 0, 0, 0, 23]);
        assert_eq!(w.effects.blood.pools, [-1; 4]);
        assert_eq!(w.effects.slots.next, 7);
    }

    /// A map's entry (effects.rs:402-412, decision BLOOD (4)): map0_s00's 200 slots all free and its 150 pools none, the
    /// next slot the first, and Harry started over after (his exhaustion 0).
    #[test]
    fn entering_a_map_resets_the_blood() {
        use crate::effects::blood::Slot;
        let mut data = data();
        (data.maps.maps[0].effect_slots, data.maps.maps[0].pool_slots) = (200, 150);
        let mut w = World::new(Arc::new(data));
        w.map.name = "map0_s00".into();
        w.harry.bones.fit(18);
        w.effects.slots.list = vec![Slot::Pool(Default::default()); 3];
        w.effects.blood.pools = vec![0, 1];
        w.effects.slots.next = 2;
        w.harry.exhaustion = 5;
        with_services(Path::new("/nonexistent"), |s| enter_map(&mut w, s));
        assert_eq!(w.effects.slots.list, vec![Slot::default(); 200]);
        assert_eq!(w.effects.blood.pools, vec![-1; 150]);
        assert_eq!(w.effects.slots.next, 0);
        assert_eq!(w.harry.exhaustion, 0);
    }

    /// map0_s00's entry (decision WORLDINIT, map0_s00.rs:211-221): after the blood's reset the wheel is placed at
    /// (-268.32, -0.44, 245.72) metres with its starting turn (0xFE17, 0xFAE4, 0) and its sound flag cleared.
    #[test]
    fn entering_map0_s00_sets_up_the_wheel() {
        let mut w = world();
        w.map.name = "map0_s00".into();
        w.harry.bones.fit(18);
        maps::start_state(&mut w);
        with_services(Path::new("/nonexistent"), |s| enter_map(&mut w, s));
        let maps::MapState::Map0S00(state) = &w.maps else { panic!("map0_s00's state") };
        let q12 = |x: f32| (x * 4096.0) as i32;
        assert_eq!(state.wheel_position, [q12(-268.32), q12(-0.44), q12(245.72)]);
        assert_eq!(state.wheel_rotation, [0xFE17u16 as i16, 0xFAE4u16 as i16, 0]);
    }
}
