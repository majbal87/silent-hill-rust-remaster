// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The map map0_s00's own code: the snowy streets of Old Silent Hill where the game begins, and the alley where Harry
//! follows Cheryl into the nightmare.
//!
//! The story here: the opening (Harry walks out of the fog along the opening cutscene's track), Cheryl's footsteps
//! heard in the distance, Cheryl seen running away, Harry turned back where he would leave her way and stopped at a
//! dead end, three stretches where she runs ahead while Harry follows (she keeps her lead, and is gone once out of
//! sight), Harry at the alley's mouth, the camera fixed in the alley, the alley getting darker step by step along its
//! path, the lighter, the grey children and the dead body on the fence with its flies and bugs. Its music layers follow
//! the story flags, and a wheelchair's wheel spins in the alley until the nightmare ends.
//!
//! Each event function is a play state's function run once a frame: it goes through its steps (`w.states.play_steps`),
//! most steps waiting on an event command that moves to the next step when done. The map's own values from frame to
//! frame are `State`'s (decision MAPOWN), held in `w.maps`; the code's own constants (the voice commands, the
//! darkness's path, where Cheryl's steps sound as she leaves, the names it asks by) are named here.
//!
//! Facts: the translation's maps/map0_s00.rs (its maths, branches, order and values), maps/mod.rs (its helpers) and
//! maps/particles.rs:586, :605 (when the flies and bugs are placed and run); the start values are the map's file's.

use engine::Services;
use engine::scene::{self, Band, Blend, DepthBands, Id, Item, Shape, metres_from_256ths, place_from_4096ths, tint_from_bytes};

use crate::maps::places::{Hook, Place, NONE};
use crate::maps::{
    MapState, box_on_screen, clear_story_flag, distance_q6, first_character, harry_in_chunk, reset_animation, reset_movement,
    set_waypoint,
};
use crate::anim::cutscene;
use crate::effects::snow_maps::SnowMap;
use crate::environment::Transition;
use crate::events::{
    self, AnimCommand, FADE_AUTO, FADE_BLACK, FADE_SCREEN_BORDERS, FADE_START, Walker, set_story_flag, story_flag,
};
use crate::files::Asked;
use crate::maths::{self, Transform, Vector};
use crate::play::{MUSIC_FLAG_6, SESSION_CUTSCENE, SESSION_MENU};
use crate::records::anims::Cutscene;
use crate::records::pictures3d::{BUGS, FLIES};
use crate::sound::requests;
use crate::{PlayState, World, chars, effects, harry, map};

/// `x` in 4096ths, as the game writes it (`x * 4096` in single precision, cut toward zero).
const fn q12(x: f32) -> i32 {
    (x * 4096.0) as i32
}

/// `x` in 256ths, the same way.
const fn q8(x: f32) -> i32 {
    (x * 256.0) as i32
}

/// `degrees` as an angle (4096 to a turn), the same way.
const fn deg(degrees: f32) -> i16 {
    (degrees / 360.0 * 4096.0) as i32 as i16
}

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// Cheryl was seen running off; her three runs ahead, each started and over (7 is set when the cutscene into the
/// alley ends); the alley's fixed camera.
const CHERYL_SEEN: i32 = 4;
const RUN_1_STARTED: i32 = 5;
const RUN_1_OVER: i32 = 6;
const RUN_2_STARTED: i32 = 7;
const ALLEY_CAMERA: i32 = 8;
const RUN_2_OVER: i32 = 9;
const RUN_3_STARTED: i32 = 10;
const RUN_3_OVER: i32 = 11;
/// The alley gets darker, faster from the second part on, mostly dark, dark; the lighter lit; the jump to 60% darkness
/// done.
const GETTING_DARKER: i32 = 13;
const DARKER_FASTER: i32 = 14;
const MOSTLY_DARK: i32 = 15;
const DARK: i32 = 16;
const LIGHTER: i32 = 17;
const DARK_JUMP_DONE: i32 = 18;
/// The music's flags: with 23 set and 20 clear, the music's layers go.
const MUSIC_20: i32 = 20;
const MUSIC_23: i32 = 23;
/// The wheelchair's wheel stops; its sound is playing.
const WHEEL_STOPPED: i32 = 24;
const WHEEL_SOUND_ON: i32 = 188;

// ---- The code's own values (decision MAPOWN (b)) ----------------------------------------------------------------------

/// The voice commands of Cheryl seen's spoken messages, and of the nightmare's.
const VOICE_COMMANDS: [u16; 3] = [4109, 4131, 4132];
const NIGHTMARE_VOICE_COMMANDS: [u16; 2] = [4126, 4119];
/// The nightmare's spoken message and its first voice command (the alley's voice line, decision MAPOWN (c)).
const NIGHTMARE_MESSAGE: i32 = 27;

/// The darkness along the alley's path: five segments between six points (x, z, the darkness there in 4096ths), and
/// the last stretch's two.
const DARKNESS_PATH: [[i32; 3]; 6] = [
    [-372736, 995328, 0],
    [-372736, 946176, 76250],
    [-385024, 937984, 99200],
    [-409600, 937984, 143700],
    [-421888, 929792, 166600],
    [-446464, 929792, 204800],
];
const DARKNESS_END: [[i32; 3]; 2] = [[-1105920, 1048576, 0], [-1105920, 1044480, 81920]];

/// The lighter's flicker's two periods and its depth as the map starts.
const FLICKER_PERIOD_1: u8 = 64;
const FLICKER_DEPTH: u8 = 48;
const FLICKER_PERIOD_2: u8 = 64;

/// Where Cheryl's steps sound as she leaves the alley.
const CHERYL_LEAVES_ALLEY: Vector = [q12(-57.0), q12(-1.0), q12(47.0)];

/// The names the code asks by: the wheel's two models, Harry's track in the opening cutscene, the opening cutscene.
const WHEEL1_H: &str = "WHEEL1_H";
const WHEEL2_H: &str = "WHEEL2_H";
const HERO: &[u8] = b"HERO";
const OPENING_TRACK: &str = "cutscenes/OPEN";

/// The alley's ground chunk for the nightmare, and its place on the grid.
pub(crate) const NIGHTMARE_GROUND: i32 = 1287;

/// Characters: the grey children (this map's enemy), Cheryl.
pub(crate) const GREY_CHILD: i32 = 8;
const CHERYL: i32 = chars::CHERYL;

/// Sounds: Cheryl's footstep, her steps leaving the alley, a sound at an event's point, the wheel, the alley's drone,
/// the nightmare's sound 1360, the opening's wind.
const CHERYL_FOOTSTEP: i32 = 1353;
const CHERYL_STEPS_AWAY: i32 = 1354;
const POINT_SOUND: i32 = 1355;
const WHEEL_SOUND: i32 = 1358;
const DRONE: i32 = 1359;
const SOUND_1360: i32 = 1360;
const WIND: i32 = 1361;
/// The nightmare's end's music task and its controller pattern.
const NIGHTMARE_END_TASK: i32 = 22;
const NIGHTMARE_END_RUMBLE: i32 = 4;

/// The skip button's place in the controls.
const SKIP: usize = 2;
/// Harry's head bone, and his right hand's.
const HEAD: usize = 2;
const RIGHT_HAND: usize = 10;

/// Where Cheryl's distant footsteps come from, and where she reappears after the opening.
const CHERYL_X: i32 = q12(-29.5);
const CHERYL_Z: i32 = q12(128.7);

/// The three grey children of the alley: spawn flags, place, heading.
const GREY_CHILDREN: [(i32, i32, i32, i16); 3] = [
    (0, q12(-252.0), q12(223.0), deg(180.0)),
    (1, q12(-254.0), q12(221.0), deg(135.0)),
    (2, q12(-259.0), q12(232.0), deg(0.0)),
];

// ---- The map's state (decision MAPOWN (a)) ----------------------------------------------------------------------------

/// Which of the map's values the light's transition follows: the one its last change of presets named (decision
/// LIGHTFRAME).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LightValue {
    #[default]
    None,
    Dimming,
    Darkness,
    Lighter,
}

/// A bug crawling on the ground: where it is, its speed in x and z (4096ths a 30 fps frame, by 16), a mark set as it
/// is placed, its behaviour (1 wandering, 2 wandering then off, 3 going straight, 4 back to its spot, 5 fleeing Harry,
/// 6 startled) and the frames in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bug {
    pub position: Vector,
    pub speed_x: i16,
    pub speed_z: i16,
    pub placed: i8,
    pub behaviour: u8,
    pub time: u8,
}

/// A fly: where it is, its velocity, a mark set as it is placed, its behaviour (1-3 circling in three ways, 5 drawn to
/// the body or to Harry's lighter) and the frames in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fly {
    pub position: Vector,
    pub velocity: [i16; 3],
    pub placed: u8,
    pub behaviour: u8,
    pub time: u8,
}

/// The map's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The time on the opening's timeline (4096ths of a keyframe), or -1: none.
    pub cutscene_time: i32,
    /// The opening cutscene's read while it is asked, and the cutscene once taken.
    pub opening_read: Option<Asked>,
    pub opening: Option<Cutscene>,
    /// Time since Cheryl's last distant footstep (4096ths of a second).
    pub footstep_time: i32,
    /// Warp the camera when the cutscene into the alley next places it, when the alley's camera next places it, when
    /// the camera goes back to the automatic one after Cheryl is seen.
    pub warp_into_alley: bool,
    pub warp_alley: bool,
    pub warp_after_seen: bool,
    /// The voice line of Cheryl seen's spoken messages, and of the nightmare's.
    pub voice_line: u8,
    pub nightmare_voice_line: u8,
    /// How many times the nightmare placed its camera.
    pub nightmare_camera_set: i32,
    /// Cheryl's lead speed on her first and second run (4096ths of a metre a second).
    pub run_1_speed: i32,
    pub run_2_speed: i32,
    /// How dark the alley is, 0-100 in 4096ths (-1 before its first frame).
    pub darkness: i32,
    /// The lighter's light, 0-100 in 4096ths (-1 before its first frame), its two flicker clocks, the flicker's two
    /// periods and its depth.
    pub lighter_light: i32,
    pub flicker_clock_1: i16,
    pub flicker_clock_2: i16,
    pub flicker_period_1: u8,
    pub flicker_depth: u8,
    pub flicker_period_2: u8,
    /// The light faded out as the alley gets darker (4096ths of a second).
    pub dimming: i32,
    /// How many times the grey children's load was asked (0: not yet).
    pub grey_children_loaded: u8,
    /// The camera's place and look target in the opening.
    pub camera_target: Vector,
    pub look_target: Vector,
    /// The wheelchair's two wheel models (their numbers among the world objects' models), where it is, its turn.
    pub wheel_models: [usize; 2],
    pub wheel_position: Vector,
    pub wheel_rotation: [i16; 3],
    /// Which value the light's transition follows.
    pub light: LightValue,
    /// The bugs and the flies, whether each kind is out, how they behave (0 gone, 1 always scattering, 2 scattering
    /// when Harry comes near), and where they gather (the flies round the body, the bugs in three groups below it).
    pub bugs: Vec<Bug>,
    pub flies: Vec<Fly>,
    pub bugs_out: bool,
    pub flies_out: bool,
    pub bugs_mode: u8,
    pub bug_places: [Vector; 4],
    /// The step the bugs and flies last moved, and what they look like in it.
    pub bugs_shown: Option<BugsShown>,
    /// The event waiting for the file queue inside its tick before its characters' models are set up (the original's
    /// wait for its loads; Version 1 the same: reference/v1/native/src/actor/common.rs:349-357), and what it does once they are.
    pub loads_wait: Option<AfterLoads>,
}

/// The step the bugs and flies moved and what they look like in it: the game state's time (their animation's
/// frame), the pause, the flashlight and the particles' light mode (the flies' light).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BugsShown {
    pub tick: u32,
    pub state_time: i32,
    pub paused: bool,
    pub flashlight_on: bool,
    pub light_mode: i8,
}

/// What an event's last step does once its wait for the file queue is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterLoads {
    /// The opening's end: Cheryl spawned.
    Cheryl,
    /// The alley gone dark: the grey children spawned, then the event's every-frame look at their load.
    GreyChildren,
}

impl State {
    /// The values the map has as its file is read: no cutscene, the three camera warps on, the darkness and the
    /// lighter's light not started, the flicker's periods and depth, the flies out and the bugs not; every other 0.
    pub fn start() -> State {
        State {
            cutscene_time: -1,
            warp_into_alley: true,
            warp_alley: true,
            warp_after_seen: true,
            darkness: -1,
            lighter_light: -1,
            flicker_period_1: FLICKER_PERIOD_1,
            flicker_depth: FLICKER_DEPTH,
            flicker_period_2: FLICKER_PERIOD_2,
            flies_out: true,
            ..State::default()
        }
    }

    /// The value the light's transition follows (env.rs:1092-1103 reads it as it is each frame).
    pub fn light_value(&self) -> i32 {
        match self.light {
            LightValue::None => 0,
            LightValue::Dimming => self.dimming,
            LightValue::Darkness => self.darkness,
            LightValue::Lighter => self.lighter_light,
        }
    }
}

// ---- The place's row ------------------------------------------------------------------------------------------------

/// The place's name.
pub const NAME: &str = "map0_s00";

/// The place's row in the place table: its state, its hooks, its snow and rain, its characters.
pub const PLACE: Place = Place {
    name: NAME,
    start_state: Some(start_map_state),
    init_world_objects: Some(init_world_objects as Hook),
    update_world_objects: Some(update_world_objects as Hook),
    spawn: Some(spawn as Hook),
    light_value: Some(light_value),
    snow_and_rain: Some(SnowMap::Map0S00),
    particles: Some(particles),
    hand_over: Some(hand_over),
    room_music: Some(room_music),
    event: Some(event),
    waits_for_loads: Some(waits_for_loads),
    resume: Some(resume_after_loads),
    characters: CHARACTERS,
    ..NONE
};

/// Each character kind's update on this place: kinds 7, 8 and 9 the grey children's, 28
/// Cheryl's (the map's own table, read from the disc; Version 1 runs each kind's update from it:
/// reference/v1/native/src/world/map_scripts.rs:95-96, 224-231, the updates actor/enemy/stalker.rs:351-352 and
/// actor/npc/cheryl.rs:56-57).
const CHARACTERS: &[(i32, chars::Update)] = &[
    (7, chars::Update::Stalker),
    (8, chars::Update::Stalker),
    (9, chars::Update::Stalker),
    (CHERYL, chars::Update::Cheryl),
];

/// The map's state as its file is read.
fn start_map_state() -> MapState {
    MapState::Map0S00(Box::new(State::start()))
}

/// The value the light's transition follows: 0 with no state of this map's.
fn light_value(w: &World) -> i32 {
    match &w.maps {
        MapState::Map0S00(state) => state.light_value(),
        _ => 0,
    }
}

/// The spawn event (the room's characters spawn).
fn spawn(w: &mut World, _s: &mut Services<'_>) {
    spawn_grey_children(w);
}

/// The map's own particle step, run after its snow and rain (`starting`: the system starts afresh): the bugs and
/// flies placed when starting, else moved (particles.rs:596-598, :609-611).
fn particles(w: &mut World, _s: &mut Services<'_>, starting: bool) {
    if starting { place_bugs(w) } else { update_bugs(w) }
}

/// The bugs and flies handed over.
fn hand_over(w: &World, scene: &mut scene::Frame) {
    if let MapState::Map0S00(state) = &w.maps {
        hand_over_bugs(w, state, scene);
    }
}

/// The music hook, the same for room song 1 as the map starts and 0 each frame.
fn room_music(w: &mut World, s: &mut Services<'_>, _room_song: u32) {
    update_music(w, s);
}

/// The map's state (made at its start values if the map's file read has not made it).
fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map0S00(_)) {
        w.maps = MapState::Map0S00(Box::new(State::start()));
    }
    match &mut w.maps {
        MapState::Map0S00(state) => state,
        _ => unreachable!(),
    }
}

// ---- Helpers ----------------------------------------------------------------------------------------------------------

fn flag(w: &World, f: i32) -> bool {
    story_flag(w, f)
}

fn sin(w: &World, angle: i32) -> i32 {
    maths::sin(&w.data, angle)
}

fn cos(w: &World, angle: i32) -> i32 {
    maths::cos(&w.data, angle)
}

#[cfg_attr(feature = "compare", track_caller)]
fn random(w: &mut World) -> i32 {
    w.random.next_15_bits()
}

/// The event's step.
fn step(w: &World) -> i32 {
    w.states.play_steps[0]
}

fn next_step(w: &mut World) {
    crate::next_play_step(w);
}

/// Harry given his control back and play going on (`idle`: he stands idle).
fn back_to_play(w: &mut World, s: &mut Services<'_>, idle: u32) {
    harry::unfreeze(w, s, idle);
    crate::set_play_state(w, PlayState::Gameplay);
}

/// An event's last step's wait for the file queue inside its tick (the queue emptied, then the
/// characters' models set up; Version 1 the same: reference/v1/native/src/actor/common.rs:349-357 and
/// fs/queue.rs:253-273, called from maps/map0_s00.rs:385-386 and 903-907), the game's own wait over its frames (frame::wait_for_loads); once
/// it is over, what the step does after it. False while it waits: the tick resumes here (`resume_after_loads`).
fn after_loads(w: &mut World, s: &mut Services<'_>) -> bool {
    if !crate::frame::wait_for_loads(w, s) {
        return false;
    }
    chars::finish_loads(w, s);
    match st(w).loads_wait.take() {
        Some(AfterLoads::Cheryl) => {
            chars::spawn(w, CHERYL, 0, CHERYL_X, CHERYL_Z, q12(-0.3125) as i16, 1);
        }
        Some(AfterLoads::GreyChildren) => spawn_alley_grey_children(w),
        None => {}
    }
    true
}

/// An event waiting for the file queue inside its tick.
pub fn waits_for_loads(w: &World) -> bool {
    matches!(&w.maps, MapState::Map0S00(state) if state.loads_wait.is_some())
}

/// The tick resumed in an event's wait for the file queue: the wait, then the rest of the event's step and of its
/// function (the alley's look at the grey children's load). True once the event's function has ended.
pub fn resume_after_loads(w: &mut World, s: &mut Services<'_>) -> bool {
    let grey = st(w).loads_wait == Some(AfterLoads::GreyChildren);
    if !after_loads(w, s) {
        return false;
    }
    if grey {
        grey_children_load(w, s);
    }
    true
}

/// The camera placed at (`x`, `y`, `z`) from `base` at the automatic camera's speeds; warped there or moved there.
fn camera_at(w: &mut World, base: Option<Vector>, x: i32, y: i32, z: i32, warp: bool) {
    events::move_camera(w, base, x, y, z, 0, 0, 0, 0, warp);
}

/// The camera looking at (`x`, `y`, `z`) from `base`.
fn camera_look(w: &mut World, base: Option<Vector>, x: i32, y: i32, z: i32, warp: bool) {
    events::look_camera(w, base, x, y, z, 0, 0, 0, 0, warp);
}

/// Back to the automatic camera, with the logical screen's projection.
fn back_to_auto(w: &mut World, warp: bool) {
    let height = w.view.screen.height as i32;
    w.camera.back_to_auto(warp, height);
}

/// The camera's place in the world (4096ths of a metre).
fn camera_position(w: &World) -> Vector {
    w.view.camera_world.translation.map(|c| c << 4)
}

/// Cheryl (the first character's place).
fn cheryl(w: &mut World) -> &mut chars::Character {
    first_character(w)
}

/// A fade of the picture or the borders: command, out or in, kind, speed (0: the default), on the step.
fn fade(w: &mut World, command: u32, fade_out: bool, kind: i32, speed: i32) {
    events::screen_fade(w, command, fade_out, kind, speed, false);
}

// ---- Music and world objects ------------------------------------------------------------------------------------------

/// The room's music (the map's music hook, run with room song 1 as the map starts and 0 each frame): the song's layers
/// `music_layers` asks for, each at most its limit.
pub fn update_music(w: &mut World, s: &mut Services<'_>) {
    let (layers, fade_speed) = music_layers(w);
    let music_limits = w.data.maps.map(&w.map.name).map(|m| m.music.limits.clone()).unwrap_or_default();
    let mut limits = [0u8; 8];
    for (l, m) in limits.iter_mut().zip(&music_limits) {
        *l = *m;
    }
    requests::update_layers(w, s, layers, fade_speed, Some(&limits));
}

/// The layers the room's music asks for and their fade: the base layer, and each layer 1-6 whose story flag is set,
/// fading at 0.1 a second; or, once Harry is dead or the nightmare's music took over (flag 23 without 20), none,
/// fading at 0.3 (and flag 20 cleared).
fn music_layers(w: &mut World) -> (u32, i32) {
    let mut fade_speed = q12(0.1);
    let mut layers: u32 = 1 << 8;
    if w.harry.health > 0 && !(flag(w, MUSIC_23) && !flag(w, MUSIC_20)) {
        let flags = w.data.maps.map(&w.map.name).map(|m| m.music.layer_flags.clone()).unwrap_or_default();
        for i in 1..7 {
            let layer_flag = flags.get(i).map_or(0, |f| f.flag as i32);
            if flag(w, layer_flag) {
                layers |= 1 << i;
            }
        }
    } else {
        clear_story_flag(w, MUSIC_20);
        fade_speed = q12(0.3);
    }
    (layers, fade_speed)
}

/// The wheelchair's wheels as the map's world objects are set up: their models named, where they are, their starting
/// turn (x and y as the game stores them in one word, 0xFAE4FE17); the wheel's sound not playing.
pub fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let first = map::set_model_name(w, WHEEL1_H);
    let second = map::set_model_name(w, WHEEL2_H);
    let state = st(w);
    state.wheel_models = [first, second];
    state.wheel_position = [q12(-268.32), q12(-0.44), q12(245.72)];
    state.wheel_rotation[2] = 0;
    clear_story_flag(w, WHEEL_SOUND_ON);
    let rotation = &mut st(w).wheel_rotation;
    rotation[0] = 0xFE17u16 as i16;
    rotation[1] = 0xFAE4u16 as i16;
}

/// Each frame: Cheryl's runs ahead and the alley's camera while she is followed, the alley getting darker, the
/// lighter's flicker; and while the nightmare has not ended, the wheelchair's wheel spinning (with its sound) when
/// Harry is in its chunks.
pub fn update_world_objects(w: &mut World, s: &mut Services<'_>) {
    if flag(w, CHERYL_SEEN) && !flag(w, GETTING_DARKER) {
        if !flag(w, RUN_1_OVER) {
            cheryl_run_1(w);
        } else if !flag(w, RUN_2_OVER) {
            cheryl_run_2(w);
        } else if !flag(w, RUN_3_OVER) {
            cheryl_run_3(w, s);
        }
        alley_camera(w);
    }
    if flag(w, GETTING_DARKER) && !flag(w, DARK) {
        update_darkness(w, s);
    }
    if flag(w, LIGHTER) {
        flicker_lighter(w);
    }
    if flag(w, WHEEL_STOPPED) {
        return;
    }
    let [x, _, z] = w.harry.position;
    if harry_in_chunk(x, -7) && (harry_in_chunk(z, 6) || harry_in_chunk(z, 7)) {
        let spin = deg(-90.0) as i32 - (random(w) & 0x1FF);
        let delta_time = w.clock.delta_time;
        let state = st(w);
        state.wheel_rotation[2] = state.wheel_rotation[2].wrapping_add(maths::mul_fixed(delta_time, spin) as i16);
        let (models, position, rotation) = (state.wheel_models, state.wheel_position, state.wheel_rotation);
        map::add_object(w, models[0], position, rotation);
        map::add_object(w, models[1], position, rotation);
        if w.sound.requests.music_flags & MUSIC_FLAG_6 != 0 {
            clear_story_flag(w, WHEEL_SOUND_ON);
        }
        if !flag(w, WHEEL_SOUND_ON) {
            requests::stop(w, s, WIND);
            requests::request(w, s, WHEEL_SOUND);
            set_story_flag(w, WHEEL_SOUND_ON);
        }
        if !flag(w, WHEEL_STOPPED) {
            requests::update_with_falloff(w, s, WHEEL_SOUND, position, 64, q12(8.0), 0);
        }
    }
}

/// The map's spawn event: once the lighter is lit, the three grey children of the alley appear when Harry comes back
/// to their chunk and the first character's place is free.
pub fn spawn_grey_children(w: &mut World) {
    let free = w.chars.list.first().map_or(chars::NONE, |c| c.kind) == chars::NONE;
    if flag(w, LIGHTER) && free {
        let [x, _, z] = w.harry.position;
        if harry_in_chunk(x, -7) && harry_in_chunk(z, 7) {
            spawn_alley_grey_children(w);
        }
    }
}

fn spawn_alley_grey_children(w: &mut World) {
    for (flags, x, z, heading) in GREY_CHILDREN {
        chars::spawn(w, GREY_CHILD, flags, x, z, heading, 5);
    }
}

// ---- The event functions --------------------------------------------------------------------------------------------

/// The map's event function `index` (its place in the map's table of functions, as the map's file lists them; the
/// table's second place names none).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => sound_at_event_point(w, s),
        2 => opening(w, s),
        3 => footsteps_heard_1(w, s),
        4 => footsteps_heard_2(w, s),
        5 => footsteps_heard_3(w, s),
        6 => cheryl_seen(w, s),
        7 => turn_back(w, s, deg(180.0), 0, q12(-1.0)),
        8 => turn_back(w, s, deg(90.0), q12(1.0), 0),
        9 => turn_back(w, s, deg(-90.0), q12(-1.0), 0),
        10 => turn_back(w, s, q12(0.375) as i16, q12(0.7), q12(-0.7)),
        11 => cheryl_into_alley(w, s),
        12 => at_alley_mouth(w, s),
        13 => alley_gets_darker(w, s),
        14 => dead_end(w, s),
        15 => alley_nightmare(w, s),
        16 => end_nightmare(w, s),
        _ => {}
    }
}

/// The opening: the opening cutscene's track read while the borders show and the wind blows, Cheryl's model asked,
/// the picture fading in, Harry walking out of the fog along his track (two animations), wondering where Cheryl could
/// be and calling her. The skip button skips from the walk on (steps 3-12). Then Harry is free, the camera automatic,
/// and Cheryl stands where her footsteps will come from. While the timeline runs it places Harry and the camera each
/// frame.
pub fn opening(w: &mut World, s: &mut Services<'_>) {
    let mut skip = false;
    let skip_button = w.options.controls[SKIP];
    let pressed = w.input.pads.first().map(|p| p.pressed).unwrap_or_default();
    if crate::xnote::skippable(step(w) >= 3 && step(w) < 13) && pressed.any(skip_button) {
        skip = true;
        crate::end_play_steps(w);
    }
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                let asked = w.files.request_record::<Cutscene>(s.loads, OPENING_TRACK);
                st(w).opening_read = Some(asked);
                w.events.borders.step = events::BORDERS_SHOWN;
                crate::fade::fade_in_default_speed(w);
                w.play.session_flags |= SESSION_CUTSCENE;
                requests::play(w, s, WIND, 0, 144);
                next_step(w);
            }
            // The chunks' check runs every frame (the queue empty and the chunks in view in: the track's read inside
            // the event, with the game's own steps, included).
            if map::chunks_loaded(w, s) {
                next_step(w);
            }
        }
        2 => {
            if let Some(asked) = st(w).opening_read.take() {
                let track = s.loads.take::<Cutscene>(asked.load);
                st(w).opening = track;
            }
            chars::load_model(w, s, CHERYL);
            fade(w, FADE_START, false, FADE_BLACK, q12(3.0));
            st(w).cutscene_time = 0;
            next_step(w);
        }
        3 | 4 => {
            if s0 == 3 {
                events::animate(w, AnimCommand::SetState, Walker::Harry, 53, false);
                next_step(w);
            }
            advance_cutscene(w, q12(10.0), q12(22.0), true);
        }
        5 | 6 => {
            if s0 == 5 {
                events::animate(w, AnimCommand::SetState, Walker::Harry, 74, false);
                next_step(w);
            }
            advance_cutscene(w, q12(8.0), q12(26.0), true);
        }
        7 => {
            advance_cutscene(w, q12(4.0), q12(72.0), false);
            events::show_message(w, s, false, 15, 0, 0, 0, false);
        }
        8 => {
            advance_cutscene(w, q12(4.0), q12(72.0), false);
            events::wait(w, q12(0.8), false);
        }
        9 => {
            advance_cutscene(w, q12(4.0), q12(72.0), false);
            events::show_message(w, s, false, 16, 0, 0, 0, false);
        }
        10 => advance_cutscene(w, q12(4.0), q12(72.0), true),
        11 => events::wait(w, q12(1.5), false),
        12 => events::show_message(w, s, false, 19, 0, 0, 0, false),
        13 => events::wait(w, q12(1.0), false),
        _ => {
            st(w).cutscene_time = -1;
            if skip {
                back_to_play(w, s, 1);
                if crate::fade::faded_out(w) {
                    fade(w, FADE_START, false, FADE_BLACK, 0);
                }
            } else {
                back_to_play(w, s, 0);
            }
            fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0);
            back_to_auto(w, true);
            st(w).loads_wait = Some(AfterLoads::Cheryl);
            if !after_loads(w, s) {
                return;
            }
        }
    }
    let time = st(w).cutscene_time;
    if time >= 0
        && let Some(track) = st(w).opening.take()
    {
        let (position, rotation) = cutscene::character(&track, HERO, time).unwrap_or_default();
        w.harry.position = position;
        w.harry.rotation = rotation;
        let (at, along) = (cutscene::camera_at(&track, time), crate::camera::Along::track(&track, time));
        let state = st(w);
        state.camera_target = at.position;
        state.look_target = at.look_at;
        state.opening = Some(track);
        w.camera.set_projection(at.projection as i16);
        w.camera.move_along(at.position, None, along);
        w.camera.look_along(at.look_at, None, along);
    }
}

/// Moves the cutscene's timeline on at `speed` keyframes a second up to `end`; at the end, the next step when
/// `then_next`.
fn advance_cutscene(w: &mut World, speed: i32, end: i32, then_next: bool) {
    let delta_time = w.clock.delta_time;
    let state = st(w);
    let time = state.cutscene_time.wrapping_add(maths::mul_fixed(delta_time, speed));
    state.cutscene_time = time.min(end);
    if then_next && state.cutscene_time >= end {
        next_step(w);
    }
}

/// Footsteps heard at one of the three spots where Harry can first come near Cheryl's path: the picture fades to the
/// cutscene's look, Harry stops, turns to `turn`, wonders about the footsteps and walks along `waypoints` (heading, x,
/// z), then goes on. Cheryl's distant footsteps sound throughout.
fn footsteps_heard(w: &mut World, s: &mut Services<'_>, turn: i16, waypoints: &[(i16, i32, i32)]) {
    distant_footsteps(w, s);
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                fade(w, FADE_START, true, FADE_SCREEN_BORDERS, 0);
                next_step(w);
            }
            events::wait(w, q12(3.0), false);
        }
        2 => events::wait_until_harry_stops(w),
        3 | 4 => {
            if s0 == 3 {
                set_waypoint(w, false, false, 0, turn, 0, 0);
                next_step(w);
            }
            events::walk_harry(w, 53, 1, false);
        }
        5 => events::show_message(w, s, false, 20, 0, 0, 0, false),
        6 | 7 => {
            if s0 == 6 {
                for (i, &(heading, x, z)) in waypoints.iter().enumerate() {
                    set_waypoint(w, true, false, i, heading, x, z);
                }
                next_step(w);
            }
            events::walk_harry(w, 54, waypoints.len() as i32, false);
        }
        _ => crate::set_play_state(w, PlayState::Gameplay),
    }
}

/// Footsteps heard at the first spot.
fn footsteps_heard_1(w: &mut World, s: &mut Services<'_>) {
    footsteps_heard(
        w,
        s,
        deg(180.0),
        &[
            (deg(180.0), q12(-11.0), q12(141.0)),
            (deg(180.0), q12(-11.5), q12(137.0)),
            (deg(180.0), q12(-9.0), q12(133.0)),
            (deg(-135.0), q12(-10.5), q12(130.0)),
            (deg(-90.0), q12(-14.0), q12(129.0)),
            (deg(-90.0), q12(-18.0), q12(129.5)),
        ],
    );
}

/// Footsteps heard at the second spot.
fn footsteps_heard_2(w: &mut World, s: &mut Services<'_>) {
    footsteps_heard(
        w,
        s,
        deg(-135.0),
        &[
            (deg(180.0), q12(-6.0), q12(135.0)),
            (deg(-90.0), q12(-7.0), q12(131.0)),
            (deg(-90.0), q12(-11.0), q12(128.0)),
            (deg(-90.0), q12(-17.5), q12(129.5)),
        ],
    );
}

/// Footsteps heard at the third spot.
fn footsteps_heard_3(w: &mut World, s: &mut Services<'_>) {
    footsteps_heard(
        w,
        s,
        deg(-112.5),
        &[(deg(-135.0), q12(5.0), q12(129.0)), (deg(-90.0), q12(-6.0), q12(128.0)), (deg(-90.0), q12(-17.5), q12(129.5))],
    );
}

/// Harry turned back where he would leave Cheryl's way: he stops, turns to `heading` with a step's goal (`dx`, `dz`)
/// from where he is, after 0.3 s and once he stands still "I'd better follow Cheryl...", then takes the step and is
/// free.
fn turn_back(w: &mut World, s: &mut Services<'_>, heading: i16, dx: i32, dz: i32) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                set_waypoint(w, false, false, 0, heading, dx, dz);
                next_step(w);
            }
            events::wait(w, q12(0.3), false);
        }
        2 => events::wait_until_harry_stops(w),
        3 => events::show_message(w, s, false, 24, 0, 0, 0, false),
        4 => events::walk_harry(w, 54, 1, false),
        _ => back_to_play(w, s, 0),
    }
}

/// A sound at the event's map point (at half loudness, 1.2 m up) while Harry stops for 0.1 s.
fn sound_at_event_point(w: &mut World, s: &mut Services<'_>) {
    let point = w.play.event.map(|e| e.door).unwrap_or_default();
    let at = [point.x, q12(-1.2), point.z];
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                requests::play_at(w, s, POINT_SOUND, at, q8(0.5), 0);
                next_step(w);
            }
            events::wait(w, q12(0.1), false);
        }
        _ => back_to_play(w, s, 0),
    }
}

/// Harry at the alley's mouth: the camera warped to (-62, -2.24, 117) looking at (-62, -0.7, 104), Cheryl placed 9 m
/// south of Harry at x -62 facing south, the picture fading to the cutscene's look; Harry walks to x -60.5 facing west.
/// Then at half speed he turns to -135 degrees and waits 0.8 s, takes a step with the alley's camera on, waits 1 s.
/// Then the picture fades in, Cheryl's second run set up with her path's first point at (-62, 49), and Harry is free.
fn at_alley_mouth(w: &mut World, s: &mut Services<'_>) {
    if step(w) == 0 {
        camera_at(w, None, q12(-62.0), q12(-2.24), q12(117.0), true);
        camera_look(w, None, q12(-62.0), q12(-0.7), q12(104.0), true);
        events::reset_tween(w, 2);
    }
    let half_speed = |w: &mut World| w.clock.delta_time >>= 1;
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                fade(w, FADE_START, true, FADE_SCREEN_BORDERS, 0);
                let z = w.harry.position[2];
                set_waypoint(w, true, false, 0, deg(-90.0), q12(-60.5), z);
                let c = cheryl(w);
                c.position[0] = q12(-62.0);
                c.rotation[1] = deg(180.0);
                let z = w.harry.position[2].wrapping_sub(q12(9.0));
                cheryl(w).position[2] = z;
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::walk_harry(w, 54, 1, false),
        3 => {
            half_speed(w);
            set_waypoint(w, false, false, 0, deg(-135.0), 0, 0);
            events::wait(w, q12(0.8), false);
        }
        4 => {
            half_speed(w);
            set_story_flag(w, ALLEY_CAMERA);
            events::walk_harry(w, 54, 1, false);
        }
        5 => {
            half_speed(w);
            events::wait(w, q12(1.0), false);
        }
        _ => {
            fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0);
            set_story_flag(w, RUN_2_STARTED);
            set_waypoint(w, true, true, 0, deg(180.0), q12(-62.0), q12(49.0));
            back_to_play(w, s, 0);
        }
    }
}

/// A dead end: Harry stops, "A dead end? What the hell!?", and is free.
fn dead_end(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::show_message(w, s, false, 26, 0, 0, 0, false),
        _ => back_to_play(w, s, 0),
    }
}

/// Cheryl's footsteps in the distance: while Harry is 16 metres or more from her spot, every 0.8 s a footstep 16 units
/// from him toward it, at a random loudness and pitch.
pub fn distant_footsteps(w: &mut World, s: &mut Services<'_>) {
    let [hx, _, hz] = w.harry.position;
    if distance_q6(CHERYL_X.wrapping_sub(hx), CHERYL_Z.wrapping_sub(hz)) < q12(16.0) {
        return;
    }
    let delta_time = w.clock.delta_time;
    let state = st(w);
    state.footstep_time = state.footstep_time.wrapping_add(delta_time);
    if state.footstep_time > q12(0.8) {
        let angle = maths::atan2(CHERYL_X.wrapping_sub(hx), CHERYL_Z.wrapping_sub(hz)) as i16;
        let x = hx.wrapping_add(sin(w, angle as i32).wrapping_mul(16));
        let z = hz.wrapping_add(cos(w, angle as i32).wrapping_mul(16));
        let loudness = random(w) % 32 + 75;
        let pitch = (random(w) % 32 - 16) as i8;
        requests::play_pitched_at(w, s, CHERYL_FOOTSTEP, [x, 0, z], loudness, pitch);
        st(w).footstep_time = 0;
    }
}

/// Cheryl seen: Harry stops, the camera shows Cheryl ahead while the world around her loads (Harry moved there for a
/// moment), "Cheryl? Is that Cheryl!?", she runs off down the street as the camera pulls back, Harry is placed and
/// walks after her, "Where are you going?", she runs into the side street, "Hey wait...stop!"; then Harry is free.
fn cheryl_seen(w: &mut World, s: &mut Services<'_>) {
    // The camera.
    let at_cheryl = Some(cheryl(w).position);
    match step(w) {
        0 => {
            camera_at(w, None, q12(-22.0), q12(-2.4), q12(130.1), true);
            camera_look(w, at_cheryl, 0, q12(-1.0), 0, true);
        }
        1 | 2 => {
            for timer in 0..3 {
                events::reset_tween(w, timer);
            }
        }
        4..=6 => {
            let x = q12(-22.0) - events::tween_linear(w, q12(4.0), q12(5.0), 0);
            let y = q12(-2.4) - events::tween_linear(w, q12(-1.5), q12(5.0), 1);
            let z = q12(130.1) - events::tween_linear(w, q12(4.0), q12(5.0), 2);
            camera_at(w, None, x, y, z, false);
            camera_look(w, at_cheryl, 0, q12(-1.0), 0, false);
        }
        3 => camera_look(w, at_cheryl, 0, q12(-1.0), 0, false),
        _ => {
            let warp = st(w).warp_after_seen;
            back_to_auto(w, warp);
            st(w).warp_after_seen = false;
        }
    }
    // The story.
    let s0 = step(w);
    match s0 {
        0 => {
            harry::freeze(w, s);
            reset_movement(cheryl(w));
            set_waypoint(w, true, true, 0, deg(-135.0), q12(-35.0), q12(120.0));
            let [x, _, z] = w.harry.position;
            st(w).voice_line = 0;
            // Harry stands where Cheryl is for a moment, so that the chunks around her load.
            w.harry.position[0] = q12(-40.0);
            w.harry.position[2] = q12(127.0);
            map::choose_chunks(w, s);
            w.harry.position[0] = x;
            w.harry.position[2] = z;
            next_step(w);
        }
        1 | 2 => {
            if s0 == 1 {
                crate::maps::run_particles(w, s, 0);
                next_step(w);
            }
            spoken(w, s, 21);
        }
        3 => {
            cheryl(w).npc.script_speed = q12(1.8) as i16;
            events::walk_character(w, 0, 2, 1, false);
            events::wait(w, q12(1.5), false);
        }
        4 => {
            cheryl(w).npc.script_speed = q12(1.8) as i16;
            events::walk_character(w, 0, 2, 1, false);
        }
        5 | 6 => {
            if s0 == 5 {
                w.harry.position[0] = q12(-26.0);
                w.harry.position[2] = q12(127.0);
                w.harry.rotation[1] = deg(-135.0);
                set_waypoint(w, true, false, 0, deg(-135.0), q12(-29.0), q12(125.0));
                next_step(w);
            }
            events::walk_harry(w, 54, 1, false);
        }
        7 => {
            if map::choose_chunks_and_check(w, s) {
                next_step(w);
            }
        }
        8 => spoken(w, s, 22),
        9 | 10 => {
            if s0 == 9 {
                set_waypoint(w, true, true, 0, deg(-112.5), q12(-36.0), q12(119.5));
                next_step(w);
            }
            cheryl(w).npc.script_speed = q12(0.55) as i16;
            events::walk_character(w, 0, 1, 1, false);
        }
        11 => spoken(w, s, 23),
        _ => {
            fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0);
            set_story_flag(w, CHERYL_SEEN);
            back_to_play(w, s, 0);
            reset_animation(cheryl(w), false);
        }
    }
}

/// Cheryl seen's spoken message `message`, its voice line kept.
fn spoken(w: &mut World, s: &mut Services<'_>, message: i32) {
    let line = st(w).voice_line;
    let line = events::show_spoken_message(w, s, message, &VOICE_COMMANDS, line);
    st(w).voice_line = line;
}

/// Cheryl runs into the alley: she is placed ahead of Harry at the alley's mouth, Harry stops and turns, the camera
/// looks down the alley over his shoulder, he walks in after her with the camera following low behind him; then he is
/// free, the alley's camera on, Cheryl's second run set up.
fn cheryl_into_alley(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                let z = w.harry.position[2].wrapping_sub(q12(19.0));
                let c = cheryl(w);
                c.position[0] = q12(-62.0);
                c.rotation[1] = deg(180.0);
                c.position[2] = z;
                fade(w, FADE_START, true, FADE_SCREEN_BORDERS, 0);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 | 3 => {
            if s0 == 2 {
                set_waypoint(w, false, false, 0, deg(180.0), 0, 0);
                let at = Some(w.harry.position);
                camera_at(w, at, q12(0.24), q12(-4.06), q12(-5.0), true);
                camera_look(w, at, q12(-0.72), q12(-2.11), q12(-1.63), true);
                next_step(w);
            }
            events::walk_harry(w, 53, 1, false);
        }
        4 => {
            let z = w.harry.position[2].wrapping_sub(q12(10.0));
            set_waypoint(w, true, false, 0, deg(180.0), q12(-62.0), z);
            events::wait(w, q12(1.0), false);
        }
        5 => {
            events::walk_harry(w, 54, 1, false);
            events::wait(w, q12(1.0), false);
        }
        6 => {
            events::walk_harry(w, 54, 1, false);
            // The camera low behind Harry, closer as he turns, at most at z 130 (the game reads the cosine again for
            // each use).
            let heading = w.harry.rotation[1] as i32;
            let y = (cos(w, heading).wrapping_mul(q12(0.6)) >> 12) - q12(1.84);
            let ahead = (cos(w, heading).wrapping_mul(q12(2.0)) >> 12) + q12(4.0);
            let z = if w.harry.position[2].wrapping_add(ahead) < q12(130.0) {
                let ahead = (cos(w, heading).wrapping_mul(q12(2.0)) >> 12) + q12(4.0);
                w.harry.position[2].wrapping_add(ahead)
            } else {
                q12(130.0)
            };
            let warp = st(w).warp_into_alley;
            camera_at(w, None, q12(-62.0), y, z, warp);
            let [x, _, z] = w.harry.position;
            camera_look(w, None, x, q12(-0.7), z.wrapping_sub(q12(5.0)), warp);
            st(w).warp_into_alley = false;
        }
        _ => {
            back_to_play(w, s, 0);
            fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0);
            set_story_flag(w, RUN_2_STARTED);
            set_story_flag(w, ALLEY_CAMERA);
            set_waypoint(w, true, true, 0, deg(180.0), q12(-62.0), q12(49.0));
        }
    }
}

/// The alley gets darker: Harry stops (the flame's picture asked), "That's strange, it's getting darker.", waits until
/// it is dark, puts his weapon away, the light fades out over half a second, he lights the lighter ("......better
/// than nothing, I guess."); then he is free and the three grey children appear. Meanwhile the grey children are asked
/// for once the chunks are in.
fn alley_gets_darker(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                let state = st(w);
                state.dimming = 0;
                state.grey_children_loaded = 0;
                effects::read_flame(w, s);
                next_step(w);
            }
            fade(w, FADE_AUTO, true, FADE_SCREEN_BORDERS, 0);
        }
        2 => events::wait_until_harry_stops(w),
        3 | 4 => {
            if s0 == 3 {
                next_step(w);
            }
            events::show_message(w, s, false, 25, 0, 0, 0, false);
        }
        5 => events::branch_on_flag(w, DARK, 6, 5, false),
        6 => {
            if st(w).grey_children_loaded != 0 {
                next_step(w);
            }
        }
        7 | 8 => {
            if s0 == 7 {
                harry::unequip_for_cutscene(w, s);
                next_step(w);
            }
            events::animate(w, AnimCommand::AwaitEnd, Walker::Harry, 0, false);
        }
        9 | 10 => {
            if s0 == 9 {
                let to = q12(0.5);
                w.environment.change_presets(&w.data.tables3d.light, 10, 10, Some(Transition { from: 0, to }));
                st(w).light = LightValue::Dimming;
                next_step(w);
            }
            let delta_time = w.clock.delta_time;
            let state = st(w);
            state.dimming = state.dimming.wrapping_add(delta_time);
            if state.dimming > q12(0.5) {
                next_step(w);
            }
        }
        11 => {
            set_story_flag(w, LIGHTER);
            events::show_message(w, s, false, 30, 0, 0, 0, false);
        }
        _ => {
            fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0);
            back_to_play(w, s, 1);
            st(w).loads_wait = Some(AfterLoads::GreyChildren);
            if !after_loads(w, s) {
                return;
            }
        }
    }
    grey_children_load(w, s);
}

/// The alley's every-frame look: once its chunks are in, the grey children's model asked once.
fn grey_children_load(w: &mut World, s: &mut Services<'_>) {
    if st(w).grey_children_loaded == 0 && map::chunks_loaded(w, s) {
        let state = st(w);
        state.grey_children_loaded = state.grey_children_loaded.wrapping_add(1);
        chars::load_model(w, s, GREY_CHILD);
    }
}

/// The nightmare in the alley: the alley's ground chunk set, the drone over the wheel's sound, Harry walks to the fence
/// and looks up (the camera on him, then through his eyes from his head bone: he is hidden) at the dead body, "What is
/// this?"; then he is free, shown, and every grey child attacks.
fn alley_nightmare(w: &mut World, s: &mut Services<'_>) {
    // The camera.
    match step(w) {
        3 => {
            let at = Some(w.harry.position);
            if st(w).nightmare_camera_set == 0 {
                camera_at(w, None, q12(-254.63), q12(-0.77), q12(219.56), true);
                camera_look(w, at, 0, q12(-0.6), 0, true);
                let state = st(w);
                state.nightmare_camera_set = state.nightmare_camera_set.wrapping_add(1);
            }
            events::look_camera(w, at, 0, q12(-0.6), 0, 0, 0, 0, q12(0.039), false);
        }
        4 => {
            let set = st(w).nightmare_camera_set;
            if set == 1 {
                let warp = set != 0;
                w.harry.anim.visible = false;
                camera_at(w, None, q12(-250.81), q12(-0.32), q12(218.59), warp);
                camera_look(w, None, q12(-247.13), q12(-0.56), q12(217.04), warp);
                w.harry.position = [q12(-251.12), 0, q12(218.56)];
                st(w).nightmare_camera_set = set.wrapping_add(1);
            } else {
                // The camera at Harry's eyes: a point just above his head bone (256ths), in the world's 4096ths.
                let neck = if HEAD < w.harry.bones.list.len() { w.harry.bones.world(HEAD) } else { Transform::default() };
                let eyes = neck.apply([0, -38, 0]).map(|c| c << 4);
                events::move_camera(w, None, eyes[0], eyes[1], eyes[2], 0, q12(3.0), 0, 0, false);
                camera_look(w, None, q12(-247.43), q12(-1.0298), q12(217.34), false);
            }
        }
        0..=2 => {}
        _ => {
            w.harry.anim.visible = true;
            back_to_auto(w, true);
        }
    }
    // The story.
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                map::set_grid_file(w, s, NIGHTMARE_GROUND, -7, 6);
                requests::stop(w, s, WHEEL_SOUND);
                requests::play(w, s, DRONE, 0, 208);
                set_waypoint(w, true, false, 0, deg(180.0), q12(-252.0), q12(219.0));
                set_waypoint(w, true, false, 1, deg(112.5), q12(-251.0), q12(218.5));
                st(w).nightmare_voice_line = 0;
                next_step(w);
            }
            fade(w, FADE_AUTO, true, FADE_SCREEN_BORDERS, 0);
        }
        2 => events::wait_until_harry_stops(w),
        3 => events::walk_harry(w, 53, 2, false),
        4 => {
            let line = st(w).nightmare_voice_line;
            let after = events::show_spoken_message(w, s, NIGHTMARE_MESSAGE, &NIGHTMARE_VOICE_COMMANDS, line);
            // Its first command asks the alley's voice line, which starts once the Mac has its sound.
            st(w).nightmare_voice_line = after;
        }
        _ => {
            back_to_play(w, s, 0);
            fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0);
            for c in w.chars.list.iter_mut().filter(|c| c.kind == GREY_CHILD) {
                c.control_state = 0;
                c.state_step = 6;
            }
        }
    }
}

/// The nightmare ends: its sounds stop, the music task 22 and controller pattern 4 run, play goes on with Harry on the
/// ground.
fn end_nightmare(w: &mut World, s: &mut Services<'_>) {
    requests::stop(w, s, DRONE);
    requests::stop(w, s, WIND);
    requests::stop(w, s, SOUND_1360);
    requests::request(w, s, NIGHTMARE_END_TASK);
    crate::input::start_pattern(w, NIGHTMARE_END_RUMBLE);
    crate::set_play_state(w, PlayState::Gameplay);
    w.harry.position[1] = 0;
}

// ---- Cheryl running ahead -------------------------------------------------------------------------------------------

/// Whether Cheryl, near enough, is still in view: with a menu open she counts as seen; otherwise her box (2 m wide,
/// 1.5 m tall) must be on the screen.
fn cheryl_in_view(w: &mut World) -> bool {
    if w.play.session_flags & SESSION_MENU != 0 {
        return true;
    }
    let [x, y, z] = cheryl(w).position;
    box_on_screen(&w.view, x - q12(1.0), x + q12(1.0), y - q12(1.5), y, z - q12(1.0), z + q12(1.0))
}

/// Cheryl's lead speed `speed`: Harry's speed toward her plus `lead` while he runs faster than 1.8; otherwise easing
/// back to 1.8 by 0.5 a second (half the frame's time).
fn keep_lead(speed: &mut i32, delta_time: i32, harry_speed: i32, lead: i32) {
    const RUN: i32 = q12(1.8);
    let ease = delta_time >> 1;
    if harry_speed > RUN {
        *speed = harry_speed.wrapping_add(lead);
    } else if *speed > RUN {
        *speed = speed.wrapping_sub(ease).max(RUN);
    } else {
        *speed = speed.wrapping_add(ease).min(RUN);
    }
}

/// Cheryl gone: out of the way at (1, 1), her animation reset, `over` set.
fn cheryl_gone(w: &mut World, over: i32) {
    let c = cheryl(w);
    c.position[2] = 1;
    c.position[0] = 1;
    reset_animation(c, false);
    set_story_flag(w, over);
}

/// Cheryl's first run, down the street: set off on her path once; while within 16.5 m of the camera, short of the
/// side street and in view, she runs ahead at Harry's speed toward her (his heading turned toward her or toward the
/// side street, whichever is nearer) plus 0.9; out of view, she is gone.
fn cheryl_run_1(w: &mut World) {
    if !flag(w, RUN_1_STARTED) {
        set_waypoint(w, true, true, 0, deg(180.0), q12(-62.0), q12(108.0));
        reset_movement(cheryl(w));
        set_story_flag(w, RUN_1_STARTED);
    }
    let camera = camera_position(w);
    let [x, _, z] = cheryl(w).position;
    let near = distance_q6(x.wrapping_sub(camera[0]), z.wrapping_sub(camera[2])) <= q12(16.5);
    if !(near && x >= q12(-58.0) && cheryl_in_view(w)) {
        cheryl(w).npc.script_speed = 0;
        cheryl_gone(w, RUN_1_OVER);
        return;
    }
    let ([hx, _, hz], heading) = (w.harry.position, w.harry.heading as i32);
    let turn_to = |x: i32, z: i32| maths::wrap_signed(maths::atan2(x.wrapping_sub(hx), z.wrapping_sub(hz)) - heading) as i16;
    let mut turn = turn_to(x, z);
    let to_side_street = turn_to(q12(-62.0), q12(106.0));
    if (turn as i32).abs() > (to_side_street as i32).abs() {
        turn = to_side_street;
    }
    let toward = w.harry.move_speed.wrapping_mul(cos(w, turn as i32)).wrapping_mul(16) >> 16;
    let delta_time = w.clock.delta_time;
    let state = st(w);
    keep_lead(&mut state.run_1_speed, delta_time, toward, q12(0.9));
    let speed = state.run_1_speed as i16;
    cheryl(w).npc.script_speed = speed;
    events::walk_character_on(w, 0, 2, 1);
}

/// Cheryl's second run, up the alley: until it starts she stands still; then while within 14.5 m of a point 2 m
/// behind Harry, past z 49 and in view, she runs ahead at his speed away from the street plus 0.6; out of view, she is
/// gone.
fn cheryl_run_2(w: &mut World) {
    let [hx, _, hz] = w.harry.position;
    let [cx, _, cz] = cheryl(w).position;
    let distance = distance_q6(cx.wrapping_sub(hx), cz.wrapping_sub(hz).wrapping_sub(q12(2.0)));
    if !flag(w, RUN_2_STARTED) {
        reset_movement(cheryl(w));
        return;
    }
    if !(distance <= q12(14.5) && cz >= q12(49.0) && cheryl_in_view(w)) {
        cheryl_gone(w, RUN_2_OVER);
        return;
    }
    let away = w.harry.heading as i32 + deg(180.0) as i32;
    let toward = w.harry.move_speed.wrapping_mul(cos(w, away)) >> 12;
    let delta_time = w.clock.delta_time;
    let state = st(w);
    keep_lead(&mut state.run_2_speed, delta_time, toward, q12(0.6));
    let speed = state.run_2_speed as i16;
    cheryl(w).npc.script_speed = speed;
    events::walk_character_on(w, 0, 2, 1);
}

/// Cheryl's third run, out of the alley: she waits at the corner until Harry comes within 14.8 m of a point 2 m behind
/// him, then runs off and is gone past x -58, her steps sounding away.
fn cheryl_run_3(w: &mut World, s: &mut Services<'_>) {
    let [hx, _, hz] = w.harry.position;
    let [cx, _, cz] = cheryl(w).position;
    let distance = distance_q6(cx.wrapping_sub(hx), cz.wrapping_sub(hz).wrapping_sub(q12(2.0)));
    if !flag(w, RUN_3_STARTED) {
        let c = cheryl(w);
        c.position[0] = q12(-61.0);
        c.position[2] = q12(48.0);
        c.rotation[1] = deg(90.0);
        if distance < q12(14.8) {
            reset_movement(cheryl(w));
            set_story_flag(w, RUN_3_STARTED);
            set_waypoint(w, true, true, 0, deg(90.0), q12(-57.0), q12(47.0));
        }
    } else {
        cheryl(w).npc.script_speed = q12(1.8) as i16;
        events::walk_character_on(w, 0, 2, 1);
        if cheryl(w).position[0] > q12(-58.0) {
            set_story_flag(w, RUN_3_OVER);
            cheryl(w).kind = chars::NONE;
            requests::play_at(w, s, CHERYL_STEPS_AWAY, CHERYL_LEAVES_ALLEY, 128, 0);
        }
    }
}

/// The alley's camera while Cheryl is followed: at its corner a fixed shot; along the alley low behind Harry (kept
/// between x -63.5 and -61.5) looking 5 m ahead of him; past it, the automatic camera.
fn alley_camera(w: &mut World) {
    let ([x, _, z], heading) = (w.harry.position, w.harry.rotation[1] as i32);
    if !flag(w, ALLEY_CAMERA) {
        return;
    }
    if z < q12(48.0) && x > q12(-59.0) {
        let warp = st(w).warp_alley;
        camera_at(w, None, q12(-60.55), q12(-0.51), q12(47.63), warp);
        camera_look(w, None, q12(-56.91), q12(-1.26), q12(46.14), warp);
        st(w).warp_alley = false;
        return;
    }
    if z < q12(100.0) || (z < q12(121.0) && x < q12(-58.0)) {
        let camera_y = (cos(w, heading).wrapping_mul(q12(0.2)) >> 12) - q12(1.8);
        let camera_z = z.wrapping_add((cos(w, heading).wrapping_mul(q12(2.0)) >> 12) + q12(4.0));
        let camera_x = x.min(q12(-61.5)).max(q12(-63.5));
        let warp = !st(w).warp_alley;
        camera_at(w, None, camera_x, camera_y, camera_z, warp);
        camera_look(w, None, x, q12(-0.7), z.wrapping_sub(q12(5.0)), warp);
        st(w).warp_alley = true;
        return;
    }
    let warp = st(w).warp_alley;
    back_to_auto(w, warp);
    st(w).warp_alley = false;
}

// ---- The alley getting darker ---------------------------------------------------------------------------------------

/// The darkness each frame: on its first frame the light follows it (and the drone starts); with the second part
/// started, it jumps to 60% once (the snow changes, the drone louder) and then goes on ahead of Harry; before, it is
/// the darkness along the path where Harry is. At 80% the alley is mostly dark, at 100% dark.
pub fn update_darkness(w: &mut World, s: &mut Services<'_>) {
    if st(w).darkness == -1 {
        let to = q12(100.0);
        w.environment.change_presets(&w.data.tables3d.light, 6, 6, Some(Transition { from: 0, to }));
        let state = st(w);
        state.light = LightValue::Darkness;
        state.darkness = 0;
        requests::play(w, s, DRONE, 0, 224);
    }
    if flag(w, DARKER_FASTER) {
        if !flag(w, DARK_JUMP_DONE) {
            w.weather.change(6, true, true);
            set_story_flag(w, DARK_JUMP_DONE);
            requests::play(w, s, DRONE, 0, 192);
            st(w).darkness = q12(60.0);
        }
        let darkness = st(w).darkness;
        st(w).darkness = darkness_ahead(w, darkness);
    } else {
        let darkness = darkness_along_path(w);
        st(w).darkness = darkness;
    }
    if st(w).darkness >= q12(80.0) {
        set_story_flag(w, MOSTLY_DARK);
    }
    if st(w).darkness >= q12(100.0) {
        set_story_flag(w, DARK);
    }
}

/// The darkness at Harry's place along the path: on the path segment nearest him, the darkness between its two ends
/// by how far along it he is.
pub fn darkness_along_path(w: &World) -> i32 {
    let [x, _, z] = w.harry.position;
    let (mut nearest, mut nearest_along, mut best) = (0, 0, 0);
    for i in 0..5 {
        let (a, b) = (DARKNESS_PATH[i], DARKNESS_PATH[i + 1]);
        let (distance, along) = maths::distance_to_segment(&w.data, [x, z], [a[0], a[1]], [b[0], b[1]]);
        let distance = distance as i32;
        if i == 0 || distance < nearest {
            nearest = distance;
            nearest_along = along as i16 as i32;
            best = i;
        }
    }
    let (a, b) = (DARKNESS_PATH[best], DARKNESS_PATH[best + 1]);
    maths::mul_fixed(b[2].wrapping_sub(a[2]), nearest_along).wrapping_add(a[2])
}

/// The darkness from the second part on: during an event function it stays until the alley is mostly dark; in play,
/// until then it is at least the darkness along the last stretch (60% on, from x -200); once mostly dark it grows by
/// 9% a second.
pub fn darkness_ahead(w: &World, darkness: i32) -> i32 {
    if !flag(w, MOSTLY_DARK) {
        if w.states.play_state == PlayState::EventCall {
            return darkness;
        }
        let [x, _, z] = w.harry.position;
        let mut on_path = 0;
        if x < q12(-200.0) {
            let [a, b] = DARKNESS_END;
            let (_, along) = maths::distance_to_segment(&w.data, [x, z], [a[0], a[1]], [b[0], b[1]]);
            let step = maths::mul_fixed(b[2].wrapping_sub(a[2]), along as i16 as i32).wrapping_add(q12(60.0));
            on_path = a[2].wrapping_add(step);
        }
        return on_path.max(darkness);
    }
    maths::mul_fixed(w.clock.delta_time, q12(9.0)).wrapping_add(darkness)
}

/// The lighter's flickering light: two clocks, each wrapping at a random period (the first also picking a random
/// depth), the light 4 plus a wave of the second clock whose size follows the first, never below 0. On its first
/// frame the light follows it.
pub fn flicker_lighter(w: &mut World) {
    if st(w).lighter_light == -1 {
        let to = q12(100.0);
        w.environment.change_presets(&w.data.tables3d.light, 6, 6, Some(Transition { from: 0, to }));
        let state = st(w);
        state.light = LightValue::Lighter;
        state.lighter_light = 0;
    }
    let dt = w.clock.delta_time as i16;
    let state = st(w);
    state.flicker_clock_1 = state.flicker_clock_1.wrapping_add(dt);
    // (The game also keeps the first phase's low 12 bits as it wraps, and overwrites them before reading.)
    if (state.flicker_clock_1 as i32 * state.flicker_period_1 as i32) >> 6 >= q12(1.0) {
        let period = (random(w) % 64 + 32) as u8;
        let depth = (random(w) % 32 + 32) as u8;
        let state = st(w);
        state.flicker_clock_1 = 0;
        state.flicker_period_1 = period;
        state.flicker_depth = depth;
    }
    let (depth, clock_2) = (st(w).flicker_depth, st(w).flicker_clock_2);
    let phase_0 = (depth as i32).wrapping_mul(sin(w, clock_2 as i32)) >> 12;
    let state = st(w);
    state.flicker_clock_2 = state.flicker_clock_2.wrapping_add(dt);
    let mut phase_1 = (state.flicker_clock_2 as i32 * state.flicker_period_2 as i32) >> 6;
    if phase_1 >= q12(1.0) {
        let period = (random(w) % 64 + 32) as u8;
        let state = st(w);
        state.flicker_clock_2 = 0;
        state.flicker_period_2 = period;
        phase_1 &= 0xFFF;
    }
    let size = (phase_0.wrapping_mul(q12(4.5)) >> 6) + q12(2.5);
    let light = (size.wrapping_mul(sin(w, phase_1)) >> 12) + q12(4.0);
    st(w).lighter_light = light.max(0);
}

// ---- The flies and bugs on the dead body ----------------------------------------------------------------------------

/// The flies and bugs set up as the snow starts afresh: their places (the body, and three spots on the ground below
/// it), both kinds out (20 flies, 60 bugs), scattering when Harry comes near.
pub fn place_bugs(w: &mut World) {
    let places = [
        [q12(-258.0), q12(-1.4), q12(244.1)],
        [q12(-254.5), 0, q12(220.5)],
        [q12(-249.4), 0, q12(219.5)],
        [q12(-250.5), 0, q12(217.7)],
    ];
    let state = st(w);
    state.flies_out = true;
    state.bugs_out = true;
    state.flies.resize(20, Fly::default());
    state.bugs.resize(60, Bug::default());
    set_bugs(w, 2, places);
}

/// How the flies and bugs behave (`mode`: 0 gone, 1 always scattering, 2 scattering when Harry comes near; the
/// particles' light mode set again); with 2 they start afresh round `places`: the bugs within a metre of their spots,
/// the flies within 2.5 m of the body and up to 4 m above it.
pub fn set_bugs(w: &mut World, mode: u8, places: [Vector; 4]) {
    st(w).bugs_mode = mode;
    if mode == 0 {
        return;
    }
    let light_mode = w.effects.particles.light_mode as i32;
    w.effects.particles.set_light_mode(&mut w.weather, light_mode);
    if mode != 2 {
        return;
    }
    st(w).bug_places = places;
    if st(w).bugs_out {
        for i in 0..st(w).bugs.len() {
            let spot = places[i / 20 + 1];
            let x = spot[0].wrapping_add(random(w) % 4096 - 2048);
            let z = spot[2].wrapping_add(random(w) % 4096 - 2048);
            let bug = &mut st(w).bugs[i];
            bug.position = [x, spot[1], z];
            bug.behaviour = 1;
            bug.placed = 1;
            bug.time = 0;
            bug.speed_x = 0;
            bug.speed_z = 0;
        }
    }
    if st(w).flies_out {
        let body = places[0];
        for i in 0..st(w).flies.len() {
            let x = body[0].wrapping_add(random(w) % 20480 - 10240);
            // (A negative random number's remainder: the flies start above the body.)
            let y = body[1].wrapping_add(random(w).wrapping_neg() % 16384);
            let z = body[2].wrapping_add(random(w) % 20480 - 10240);
            let fly = &mut st(w).flies[i];
            fly.position = [x, y, z];
            fly.behaviour = 1;
            fly.placed = 1;
            fly.velocity[0] = 0;
            fly.velocity[2] = 0;
        }
    }
}

/// Whether Harry is within 40 m (by x plus z) of the body or the first group of bugs.
fn harry_near_bugs(w: &mut World) -> bool {
    let [x, _, z] = w.harry.position;
    let places = st(w).bug_places;
    let near = |p: Vector| x.wrapping_sub(p[0]).wrapping_abs().wrapping_add(z.wrapping_sub(p[2]).wrapping_abs()) < 0x28000;
    near(places[0]) || near(places[1])
}

/// Whether a bug at `at` scatters: always (mode 1), or within a metre of Harry (mode 2).
fn bug_disturbed(w: &mut World, at: Vector) -> bool {
    match st(w).bugs_mode {
        1 => true,
        2 => {
            let dx = w.harry.position[0].wrapping_sub(at[0]) >> 4;
            let dz = w.harry.position[2].wrapping_sub(at[2]) >> 4;
            maths::sqrt(dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz)) as u32) < 256
        }
        _ => false,
    }
}

/// The flies and bugs each frame, while out (in mode 2 only near Harry): the bugs moved (scattering as
/// `bug_disturbed` says), then the flies (each startled one time in 65), in the order the game moves and draws them;
/// what they look like this step noted for the hand-over. (The game also works out the outline of the flashlight's
/// light on the ground here and counts its corners, which nothing reads.)
pub fn update_bugs(w: &mut World) {
    let mode = st(w).bugs_mode;
    if mode == 0 || (mode == 2 && !harry_near_bugs(w)) {
        return;
    }
    if st(w).bugs_out {
        for i in 0..st(w).bugs.len() {
            let at = st(w).bugs[i].position;
            let disturbed = bug_disturbed(w, at);
            move_bug(w, i, disturbed);
        }
    }
    if st(w).flies_out {
        for i in 0..st(w).flies.len() {
            let disturbed = (random(w) % 65) >> 6 != 0;
            move_fly(w, i, disturbed);
        }
    }
    let shown = BugsShown {
        tick: w.clock.ticks,
        state_time: w.states.state_time,
        paused: w.effects.particles.paused,
        flashlight_on: w.environment.flashlight_on,
        light_mode: w.effects.particles.light_mode,
    };
    st(w).bugs_shown = Some(shown);
}

/// The frame (0-3) of a bug's or fly's 4-frame animation: by its number, moving on every 2 frames of the game state
/// unless the game is paused.
fn animation_frame(shown: &BugsShown, i: usize) -> i32 {
    let i = i as i32;
    if shown.paused { i & 3 } else { (i + (shown.state_time as u32 % 8 / 2) as i32) & 3 }
}

/// The size of a bug's or fly's square by its depth: 16 near, down to 3 far.
fn size_by_depth(depth_16: i32) -> i32 {
    let size = if depth_16 >= 13 { 3 } else { (16 - depth_16) as u8 };
    (if size >= 3 { size.min(16) } else { 3 }) as i32
}

/// The bugs' and flies' depth rule: picture `name`, its square 16 lines big near, a line smaller each quarter metre
/// deeper, 3 from 3.25 m.
fn bug_bands(name: &str) -> DepthBands {
    let bands = (0..14).map(|k| Band { from: k as f32 / 4.0, picture: crate::map::meshes::picture(name), lines: size_by_depth(k) as f32, places: None });
    DepthBands { bands: bands.collect() }
}

/// The view depth (256ths of a metre) of a world place `at` (4096ths) seen through `view`, none behind the eye.
fn view_depth(view: &Transform, at: Vector) -> i32 {
    view.apply(at.map(|c| c >> 4))[2].max(0)
}

/// The bugs and flies handed over on a step they moved (map0_s00.rs's drawing): each a sprite facing the camera,
/// its 16 x 16 frame of the animation, 16 to 3 lines big by its depth (the game's band rule as data); the bugs grey,
/// subtracted; the flies in the snow's colour lit by the light where the game asks it, opaque. Only as near and as far
/// as the game draws them.
pub fn hand_over_bugs(w: &World, state: &State, scene: &mut scene::Frame) {
    let Some(shown) = state.bugs_shown.filter(|s| s.tick == w.clock.ticks) else { return };
    let identity = Transform { rotation: [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]], translation: [0; 3] };
    let view = w.view.view_of(&identity);
    let distance = w.view.distance.max(1) as f32;
    let square = |kind: u16, i: usize, at: Vector, vz: i32, u: i32, name: &str, blend: Blend, colour: [u8; 3]| {
        let u = u as f32;
        let side = metres_from_256ths(vz) * size_by_depth(vz >> 6) as f32 / distance;
        Item {
            id: Id::of(kind, i as u64),
            shape: Shape::Sprite {
                place: place_from_4096ths(at),
                size: [side, side],
                places: [[u, 240.0], [u + 16.0, 240.0], [u, 255.0], [u + 16.0, 255.0]],
                from_corner: true,
            },
            picture: crate::map::meshes::picture(name),
            colour: tint_from_bytes(colour),
            blend,
            dither: true,
            mark: None,
            bands: Some(bug_bands(name)),
            lit: false,
            nearer: 0.0,
            ordered_at: None,
            ordered_nearer: None,
            layer: 0,
            cut: false,
            flame: false,
            light: None,
        }
    };
    if state.bugs_out {
        for (i, bug) in state.bugs.iter().enumerate() {
            let vz = view_depth(&view, bug.position);
            if (vz >> 3) > 32 && (vz >> 3) < 1023 {
                let u = 64 + 16 * animation_frame(&shown, i);
                scene.hand_item(square(effects::ids::BUGS, i, bug.position, vz, u, BUGS, Blend::Subtract, [0x80; 3]));
            }
        }
    }
    if state.flies_out {
        let snow = w.effects.particles.colours[0];
        for (i, fly) in state.flies.iter().enumerate() {
            let at = fly.position;
            let vz = view_depth(&view, at);
            if !(1..1023).contains(&(vz >> 3)) {
                continue;
            }
            let [hx, hy, hz] = w.harry.position;
            let lit = w.light.shade_at(hx.wrapping_add(at[0]), hy.wrapping_add(at[1]), hz.wrapping_add(at[2]));
            let light_here = if lit == 0 { 1 } else { lit.min(176) };
            let add = match (shown.flashlight_on, shown.light_mode) {
                (true, 1 | 4 | 10) => light_here,
                (true, 7 | 9 | 11) => 0,
                (true, _) => light_here >> 3,
                (false, 1 | 4 | 10) => light_here,
                (false, _) => 0,
            };
            let colour = snow.map(|c| c.wrapping_add(add));
            let u = 16 * animation_frame(&shown, i);
            scene.hand_item(square(effects::ids::FLIES, i, at, vz, u, FLIES, Blend::Opaque, colour));
        }
    }
}

/// A random number in -`n`..=`n` from `rand`.
fn wobble(rand: i32, n: i32) -> i32 {
    rand % (2 * n + 1) - n
}

/// Moves fly `i` (unless paused): along its velocity (kept within ±255), then by its behaviour: circling (1: x and z
/// along a circle of its time; 2: z twice as fast; 3: a straight line in a random direction) with a little up and
/// down, switching at random after 128 frames and more, drawn to the body when disturbed (5: toward the body, or with
/// the match held up toward Harry's right hand for the later flies) for 80 frames and more.
fn move_fly(w: &mut World, i: usize, disturbed: bool) {
    if w.effects.particles.paused {
        return;
    }
    let dt = w.clock.delta_time;
    let f = &mut st(w).flies[i];
    for k in 0..3 {
        f.position[k] = f.position[k].wrapping_add((f.velocity[k] as i32).wrapping_mul(dt) / 136);
    }
    f.velocity[0] = (f.velocity[0] as i32).clamp(-256, 255) as i16;
    f.velocity[1] = (f.velocity[1] as i32).clamp(-255, 255) as i16;
    f.velocity[2] = (f.velocity[2] as i32).clamp(-255, 255) as i16;
    let bob = |w: &mut World| {
        let r = random(w);
        let f = &mut st(w).flies[i];
        f.velocity[1] = f.velocity[1].wrapping_add(wobble(r, 4) as i16);
        f.velocity[1] = (f.velocity[1] as i32).clamp(-16, 16) as i16;
    };
    // After `limit` frames (and a random part) a new circling behaviour; disturbed, drawn to the body.
    let switch_after = |w: &mut World, range: i32, limit: i32| {
        let t = st(w).flies[i].time as i32;
        if random(w) % range + limit < t {
            let behaviour = (random(w) % 3 + 1) as u8;
            let f = &mut st(w).flies[i];
            f.behaviour = behaviour;
            f.time = 0;
        } else {
            let f = &mut st(w).flies[i];
            f.time = f.time.wrapping_add(1);
        }
        if disturbed {
            let f = &mut st(w).flies[i];
            f.behaviour = 5;
            f.time = 0;
        }
    };
    match st(w).flies[i].behaviour {
        behaviour @ (1 | 2) => {
            bob(w);
            let phase = (st(w).flies[i].time as i32).wrapping_add(i as i32);
            let z_shift = if behaviour == 1 { 5 } else { 6 };
            let dx = (sin(w, phase << 5).wrapping_mul(40) >> 12) as i16;
            let dz = (cos(w, phase << z_shift).wrapping_mul(40) >> 12) as i16;
            let f = &mut st(w).flies[i];
            f.velocity[0] = f.velocity[0].wrapping_add(dx);
            f.velocity[2] = f.velocity[2].wrapping_add(dz);
            switch_after(w, if behaviour == 1 { 32 } else { 64 }, 128);
        }
        3 => {
            bob(w);
            if st(w).flies[i].time == 0 {
                let angle = (random(w) % 4096) as i16 as i32;
                // (Both from the sine: the game's.)
                let vx = (sin(w, angle).wrapping_mul(5) as u32 >> 7) as i16;
                let vz = (sin(w, angle).wrapping_mul(5) as u32 >> 7) as i16;
                let f = &mut st(w).flies[i];
                f.velocity[0] = vx;
                f.velocity[2] = vz;
            }
            switch_after(w, 128, 100);
        }
        5 => {
            let position = st(w).flies[i].position;
            let to_body = (i as i32) < random(w) % 10 + 10 || !w.harry.match_lit;
            let (dx, dy, dz) = if to_body {
                let body = st(w).bug_places[0];
                (body[0].wrapping_sub(position[0]) >> 4, body[1].wrapping_sub(position[1]) >> 4, body[2].wrapping_sub(position[2]) >> 4)
            } else {
                // Harry's right hand: its world system's move (256ths).
                let hand = if RIGHT_HAND < w.harry.bones.list.len() { w.harry.bones.world(RIGHT_HAND) } else { Transform::default() };
                let t = hand.translation;
                (t[0].wrapping_sub(position[0] >> 4), t[1].wrapping_sub(position[1] >> 4), t[2].wrapping_sub(position[2] >> 4))
            };
            let flat = maths::sqrt(dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz)) as u32) as i32;
            let heading = maths::atan2(dx, dz) as i16 as i32;
            let climb = maths::atan2(dy, flat) as i16 as i32;
            let (vx, vz, vy) = (
                (sin(w, heading).wrapping_mul(80) >> 12) as i16,
                (cos(w, heading).wrapping_mul(80) >> 12) as i16,
                (sin(w, climb).wrapping_mul(40) >> 12) as i16,
            );
            let f = &mut st(w).flies[i];
            f.velocity[0] = f.velocity[0].wrapping_add(vx);
            f.velocity[2] = f.velocity[2].wrapping_add(vz);
            f.velocity[1] = f.velocity[1].wrapping_add(vy);
            let t = f.time as i32;
            if random(w) % 64 + 80 < t || (disturbed && st(w).flies[i].time > 80) {
                let behaviour = (random(w) % 3 + 1) as u8;
                let f = &mut st(w).flies[i];
                f.time = 0;
                f.behaviour = behaviour;
            } else {
                let f = &mut st(w).flies[i];
                f.time = f.time.wrapping_add(1);
            }
        }
        _ => {}
    }
}

/// Bug `i`.
fn bug_at(w: &mut World, i: usize) -> &mut Bug {
    &mut st(w).bugs[i]
}

/// Moves bug `i` on the ground (unless paused) by its behaviour: wandering at random (1, 2: switching after 100-227
/// frames to going straight or back to its spot), going straight (3), back to its spot (4, for up to 192 frames),
/// fleeing Harry fast when disturbed (5, 16 frames), startled (6); speeds kept within ±20 (±64 fleeing).
fn move_bug(w: &mut World, i: usize, disturbed: bool) {
    if w.effects.particles.paused {
        return;
    }
    let dt = w.clock.delta_time;
    let b = &mut st(w).bugs[i];
    b.position[0] = b.position[0].wrapping_add((b.speed_x as i32).wrapping_mul(dt) / 136);
    b.position[2] = b.position[2].wrapping_add((b.speed_z as i32).wrapping_mul(dt) / 136);
    let wander = |w: &mut World| {
        let (rx, rz) = (random(w), random(w));
        let b = bug_at(w, i);
        b.speed_x = b.speed_x.wrapping_add(wobble(rx, 4) as i16);
        b.speed_z = b.speed_z.wrapping_add(wobble(rz, 4) as i16);
    };
    let random_bit = |w: &mut World| random(w) % 2;
    let tick = |w: &mut World| {
        let b = bug_at(w, i);
        b.time = b.time.wrapping_add(1);
    };
    let later = |w: &mut World| {
        let t = bug_at(w, i).time as i32;
        t > random(w) % 128 + 100
    };
    let toward = |w: &mut World, angle: i32, scale: u32| {
        let (s_, c_) = (sin(w, angle), cos(w, angle));
        let b = bug_at(w, i);
        b.speed_x = (s_.wrapping_mul(3) as u32 / scale) as i16;
        b.speed_z = (c_.wrapping_mul(3) as u32 / scale) as i16;
    };
    match bug_at(w, i).behaviour {
        1 => {
            tick(w);
            if disturbed {
                if random_bit(w) != 0 {
                    let b = bug_at(w, i);
                    b.behaviour = 5;
                    b.time = 0;
                } else {
                    bug_at(w, i).behaviour = 6;
                }
            }
            if later(w) {
                let behaviour = (random_bit(w) * 3 + 1) as u8;
                let b = bug_at(w, i);
                b.behaviour = behaviour;
                b.time = 0;
            }
            wander(w);
        }
        2 => {
            tick(w);
            if disturbed {
                let b = bug_at(w, i);
                b.behaviour = 5;
                b.time = 0;
            }
            wander(w);
            if later(w) {
                let behaviour = (random_bit(w) + 3) as u8;
                let b = bug_at(w, i);
                b.behaviour = behaviour;
                b.time = 0;
                let angle = (random(w) % 4096) as i16 as i32;
                toward(w, angle, 0x100);
            }
        }
        3 => {
            tick(w);
            if later(w) {
                let b = bug_at(w, i);
                b.behaviour = 2;
                b.speed_z = 0;
                b.speed_x = 0;
                b.time = 0;
            }
            if disturbed {
                let b = bug_at(w, i);
                b.behaviour = 5;
                b.time = 0;
            }
        }
        4 => {
            tick(w);
            let spot = st(w).bug_places[i / 20 + 1];
            let at = bug_at(w, i).position;
            let (dx, dz) = (spot[0].wrapping_sub(at[0]), spot[2].wrapping_sub(at[2]));
            toward(w, maths::atan2(dx, dz) as i16 as i32, 0x100);
            if disturbed {
                let behaviour = (random_bit(w) + 5) as u8;
                let b = bug_at(w, i);
                b.behaviour = behaviour;
                b.time = 0;
            }
            if bug_at(w, i).time > 192 {
                let behaviour = (random_bit(w) + 1) as u8;
                let b = bug_at(w, i);
                b.behaviour = behaviour;
                b.speed_z = 0;
                b.speed_x = 0;
                b.time = 0;
            }
        }
        5 => {
            if bug_at(w, i).time == 0 {
                let at = bug_at(w, i).position;
                let dx = at[0].wrapping_sub(w.harry.position[0]) >> 4;
                let dz = at[2].wrapping_sub(w.harry.position[2]) >> 4;
                toward(w, maths::atan2(dx, dz) as i16 as i32, 0x10);
            }
            if disturbed {
                bug_at(w, i).time = 0;
            }
            if bug_at(w, i).time > 16 {
                let b = bug_at(w, i);
                b.behaviour = 2;
                b.time = 0;
            }
            tick(w);
        }
        6 => {
            tick(w);
            let t = bug_at(w, i).time as i32;
            if t > random_bit(w) + 20 {
                if disturbed {
                    let behaviour = (random_bit(w) + 5) as u8;
                    let b = bug_at(w, i);
                    b.behaviour = behaviour;
                    b.time = 0;
                } else {
                    bug_at(w, i).behaviour = (random_bit(w) * 3 + 1) as u8;
                }
            }
            wander(w);
        }
        _ => {}
    }
    let b = bug_at(w, i);
    let limit = if b.behaviour == 5 { 64 } else { 20 };
    b.speed_x = (b.speed_x as i32).clamp(-limit, limit) as i16;
    b.speed_z = (b.speed_z as i32).clamp(-limit, limit) as i16;
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::chars::testing::with_services;
    use crate::events::testing::{map0_s00, world};
    use crate::input::Pad;
    use crate::maps::{self, start_state};
    use crate::records::anims::{CameraKey, CameraTrack, CharacterKey, CharacterTrack, Segment};
    use crate::records::maps::{LayerFlag, Message, Music};

    /// A folder of records for one test.
    fn records(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("sh-map0-s00-{name}-{}", std::process::id()))
    }

    /// map0_s00's world at 30 frames a second with its state made as its file is read.
    fn map_world() -> World {
        let mut w = world(map0_s00());
        start_state(&mut w);
        w.harry.health = 4096;
        w
    }

    /// One frame: a new frame for the file queue, `f`, then the queue's entries that are in finished (the game updates
    /// its queue after the frame's game code).
    fn frame(w: &mut World, s: &mut Services<'_>, f: impl FnOnce(&mut World, &mut Services<'_>)) {
        s.loads.settle();
        w.files.new_frame();
        f(w, s);
        w.files.finish_in(s.loads, s.textures);
    }

    /// The opening cutscene's record: Harry's track and the camera's, one keyframe each, one segment of 100 frames.
    fn write_opening(dir: &std::path::Path) {
        let mut opening = Cutscene {
            origin: [0; 3],
            segments: vec![Segment { start: 0, frames: 100 }],
            characters: vec![CharacterTrack {
                name: HERO.to_vec(),
                holds: vec![],
                keyframes: vec![CharacterKey { position: [10, 0, 20], rotation: [0, 512, 0] }],
            }],
            camera: CameraTrack {
                holds: vec![],
                keyframes: vec![CameraKey { position: [1, -2, 3], look_at: [4, 5, 6], unused_angle: 0, projection: 300 }],
            },
        };
        engine::named::write_record(dir, "OPEN", &mut opening).unwrap();
    }

    fn state(w: &World) -> &State {
        match &w.maps {
            MapState::Map0S00(s) => s,
            _ => panic!("no map0_s00 state"),
        }
    }

    /// The opening's first steps (map0_s00.rs:326-345): at its start Harry frozen, the cutscene borders shown at once
    /// (their step 20), the cutscene switch on, the step moved on; the next waits for the queue to empty (the track's
    /// read: its time inside the event is the file queue's, files/queue.rs) and the chunks; the third takes the track
    /// and starts its timeline at 0, which then places Harry and the camera each frame.
    #[test]
    fn opening_steps_0_to_2() {
        let dir = records("opening");
        write_opening(&dir);
        with_services(&dir, |s| {
            let mut w = map_world();
            // The map's chunks in (none here but the global library's read) before the event starts.
            let mut tries = 0;
            while !map::chunks_loaded(&mut w, s) {
                s.loads.settle();
                w.files.update(s.loads, s.textures);
                tries += 1;
                assert!(tries < 5000, "the chunks are not in");
            }
            frame(&mut w, s, |w, s| opening(w, s));
            assert_eq!(w.events.borders.step, events::BORDERS_SHOWN);
            assert_eq!(w.events.borders.step, 20);
            assert_eq!(w.play.session_flags & SESSION_CUTSCENE, SESSION_CUTSCENE);
            assert!(w.harry.control_disabled && w.harry.frozen);
            assert_eq!(step(&w), 1);
            assert_eq!(state(&w).cutscene_time, -1, "no timeline yet");
            let mut frames = 0;
            while step(&w) == 1 {
                frame(&mut w, s, |w, s| opening(w, s));
                frames += 1;
                assert!(frames <= 10, "still waiting after the track is in");
            }
            assert_eq!(w.files.length(), 0, "step 2 once the queue is empty");
            frame(&mut w, s, |w, s| opening(w, s));
            assert_eq!((step(&w), state(&w).cutscene_time), (3, 0));
            // Harry and the camera placed by the track at time 0 (256ths from the origin, as the world's 4096ths).
            assert_eq!((w.harry.position, w.harry.rotation), ([160, 0, 320], [0, 512, 0]));
            assert_eq!((w.camera.target, w.camera.look_target, w.camera.projection), ([16, -32, 48], [64, 80, 96], 300));
        });
    }

    /// The opening's timeline (map0_s00.rs:346-375): steps 3-4 run it at 10 keyframes a second to 22 (67 frames at
    /// 1360 a frame), steps 5-6 at 8 to 26 (16 frames at 1088), the wait after the first message 0.8 s (25 frames of
    /// the raw 136), steps 10 and 11 run it at 4 to 72 and then wait 1.5 s.
    #[test]
    fn opening_waits() {
        with_services(&records("waits"), |s| {
            let mut w = map_world();
            st(&mut w).cutscene_time = 0;
            w.states.play_steps[0] = 3;
            let mut frames = 0;
            while step(&w) < 5 {
                frame(&mut w, s, |w, s| opening(w, s));
                frames += 1;
            }
            assert_eq!((frames, state(&w).cutscene_time), (67, q12(22.0)));
            assert_eq!(w.harry.state, 53, "the walk's state set on step 3");
            frames = 0;
            while step(&w) < 7 {
                frame(&mut w, s, |w, s| opening(w, s));
                frames += 1;
            }
            assert_eq!((frames, state(&w).cutscene_time), (16, q12(26.0)));
            assert_eq!(w.harry.state, 74);
            crate::set_play_step(&mut w, 8);
            frames = 0;
            while step(&w) == 8 {
                frame(&mut w, s, |w, s| opening(w, s));
                frames += 1;
            }
            assert_eq!((frames, step(&w)), (25, 9));
            st(&mut w).cutscene_time = q12(70.0);
            crate::set_play_step(&mut w, 10);
            frames = 0;
            while step(&w) == 10 {
                frame(&mut w, s, |w, s| opening(w, s));
                frames += 1;
            }
            // 8192 to go at 544 a frame.
            assert_eq!((frames, state(&w).cutscene_time), (16, q12(72.0)));
            frames = 0;
            while step(&w) == 11 {
                frame(&mut w, s, |w, s| opening(w, s));
                frames += 1;
            }
            assert_eq!(frames, 46, "1.5 s: 6144 passed at the 46th 136");
        });
    }

    /// START skips the opening from its steps 3 to 12 (map0_s00.rs:319-322, :376-392): the steps end, Harry is free
    /// standing idle, play goes on, the camera back to the automatic one, Cheryl at her spot; at steps 2 and 13 it does
    /// nothing.
    #[test]
    fn opening_skip() {
        for (at, skips) in [(2, false), (3, true), (7, true), (12, true), (13, false)] {
            with_services(&records("skip"), |s| {
                let mut w = map_world();
                // START: the controller's bit 11, named as the skip button.
                let mut start = w.options.controls[SKIP];
                start.0 = 1 << 11;
                w.options.controls[SKIP] = start;
                w.input.pads = vec![Pad { held: start, pressed: start, ..Pad::default() }];
                w.states.play_state = PlayState::EventCall;
                st(&mut w).cutscene_time = 0;
                w.harry.control_disabled = true;
                crate::set_play_step(&mut w, at);
                frame(&mut w, s, |w, s| opening(w, s));
                let skipped = w.states.play_state == PlayState::Gameplay;
                assert_eq!(skipped, skips, "step {at}");
                if skips {
                    assert_eq!(state(&w).cutscene_time, -1);
                    assert!(!w.harry.control_disabled);
                    // The wait for the file queue inside the tick, its queue empty: a frame
                    // before its look, a frame after; then Cheryl (Version 1 the same:
                    // reference/v1/native/src/fs/queue.rs:253-273).
                    let mut waited = 0;
                    while waits_for_loads(&w) {
                        assert!(w.chars.list.is_empty() && waited < 2, "step {at}: waited {waited}");
                        frame(&mut w, s, |w, s| {
                            resume_after_loads(w, s);
                        });
                        waited += 1;
                    }
                    assert_eq!(waited, 2);
                    let c = &w.chars.list[0];
                    assert_eq!((c.kind, c.position[0], c.position[2], c.rotation[1]), (CHERYL, CHERYL_X, CHERYL_Z, -1280));
                }
            });
        }
    }

    /// The music (map0_s00.rs:190-205): the base layer (256) and each layer whose story flag is set at 0.1 a second
    /// (409); with flag 23 set and 20 clear, none at 0.3 (1228), flag 20 cleared; dead, none. map0_s00 has a music
    /// hook, another map none.
    #[test]
    fn music_layers_by_flag() {
        with_services(&records("music"), |s| {
            let mut map = map0_s00();
            map.music = Music {
                limits: vec![128; 8],
                layer_flags: [0, 3, 20, 22, 23, 21, 24].iter().map(|&flag| LayerFlag { flag }).collect(),
            };
            let mut w = world(map);
            start_state(&mut w);
            w.harry.health = 4096;
            assert_eq!(music_layers(&mut w), (256, 409));
            set_story_flag(&mut w, 3);
            set_story_flag(&mut w, 24);
            assert_eq!(music_layers(&mut w), (256 | 1 << 1 | 1 << 6, 409));
            set_story_flag(&mut w, MUSIC_20);
            set_story_flag(&mut w, MUSIC_23);
            assert_eq!(music_layers(&mut w), (256 | 1 << 1 | 1 << 2 | 1 << 4 | 1 << 6, 409), "flag 23 with 20: its layer");
            clear_story_flag(&mut w, MUSIC_20);
            assert_eq!(music_layers(&mut w), (256, 1228), "flag 23 without 20: none");
            set_story_flag(&mut w, MUSIC_20);
            w.harry.health = 0;
            assert_eq!(music_layers(&mut w), (256, 1228), "dead: none");
            assert!(!flag(&w, MUSIC_20), "flag 20 cleared");
            assert!(maps::room_music(&mut w, s, 0), "map0_s00 has a music hook");
            w.map.name = "map1_s04".into();
            assert!(!maps::room_music(&mut w, s, 0), "a place with no music rule");
        });
    }

    /// The map's characters (Version 1's anim tables by map: reference/v1/native/src/actor/common.rs:979-983): kinds 7-9 the grey children's update, 28
    /// Cheryl's, kind 1 none; every kind reads Cheryl's anim table, found by her name (here the map's first); another
    /// map has neither.
    #[test]
    fn characters_and_anim_tables() {
        let mut map = map0_s00();
        map.anim_characters = vec!["cheryl".into()];
        let mut w = world(map);
        start_state(&mut w);
        for kind in 7..=9 {
            assert_eq!(maps::character_update(&w, kind), Some(chars::Update::Stalker));
        }
        assert_eq!(maps::character_update(&w, 28), Some(chars::Update::Cheryl));
        assert_eq!(maps::character_update(&w, 1), None);
        assert_eq!(maps::character_anims(&w, 28, false), Some(0));
        assert_eq!(maps::character_anims(&w, 7, true), Some(0));
        w.map.name = "map0_s01".into();
        assert_eq!((maps::character_update(&w, 28), maps::character_anims(&w, 28, false)), (None, None));
    }

    /// The darkness (map0_s00.rs:1185-1256): its first frame starts the light's fade to presets 6 following it (from 0
    /// to 100), then it is the darkness along the path where Harry is; with the second part started it jumps to 60%
    /// once and, mostly dark, grows by 9% a second (1224 a frame); at 100% the alley is dark.
    #[test]
    fn the_darkness_grows() {
        with_services(&records("darkness"), |s| {
            let mut w = map_world();
            w.weather.settled = true;
            let [x, z, along] = DARKNESS_PATH[1];
            w.harry.position = [x, 0, z];
            update_darkness(&mut w, s);
            assert_eq!(w.environment.transition, Some(Transition { from: 0, to: q12(100.0) }));
            assert_eq!(state(&w).light, LightValue::Darkness);
            assert_eq!(state(&w).darkness, along, "at the path's second point, its darkness");
            assert_eq!(maps::light_value(&w), along, "the light follows the darkness");
            set_story_flag(&mut w, DARKER_FASTER);
            update_darkness(&mut w, s);
            assert_eq!(state(&w).darkness, q12(60.0));
            assert!(flag(&w, DARK_JUMP_DONE));
            assert_eq!(w.weather.setting, 6, "the snow changes");
            set_story_flag(&mut w, MOSTLY_DARK);
            let mut frames = 0;
            while !flag(&w, DARK) {
                let before = state(&w).darkness;
                update_darkness(&mut w, s);
                assert_eq!(state(&w).darkness, before + 1224);
                frames += 1;
            }
            assert_eq!(frames, (q12(40.0) + 1223) / 1224);
            assert_eq!(maps::light_value(&w), state(&w).darkness);
        });
    }

    /// The flies and bugs (particles.rs:586, :605; map0_s00.rs:1407-1547): placed as the snow starts (60 bugs within a
    /// metre of their three spots, 20 flies round the body), then moved on the frames after while Harry is near.
    #[test]
    fn the_bugs_are_placed_then_moved() {
        with_services(&records("bugs"), |s| {
            let mut w = map_world();
            maps::particle_extras(&mut w, s, true);
            let st0 = state(&w).clone();
            assert_eq!((st0.bugs.len(), st0.flies.len(), st0.bugs_mode), (60, 20, 2));
            for (i, b) in st0.bugs.iter().enumerate() {
                let spot = st0.bug_places[i / 20 + 1];
                assert!((b.position[0] - spot[0]).abs() <= 2048 && (b.position[2] - spot[2]).abs() <= 2048);
                assert_eq!((b.behaviour, b.speed_x, b.speed_z), (1, 0, 0));
            }
            assert_eq!(st0.bug_places[0], [q12(-258.0), q12(-1.4), q12(244.1)]);
            w.harry.position = st0.bug_places[1];
            maps::particle_extras(&mut w, s, false);
            maps::particle_extras(&mut w, s, false);
            let moved = state(&w);
            assert!(moved.bugs.iter().zip(&st0.bugs).any(|(a, b)| a.position != b.position), "the bugs move");
            assert!(moved.flies.iter().zip(&st0.flies).any(|(a, b)| a.position != b.position), "the flies move");
            // Far from Harry (mode 2) nothing moves.
            let still = moved.clone();
            w.harry.position = [0; 3];
            maps::particle_extras(&mut w, s, false);
            assert_eq!(state(&w).bugs, still.bugs);
        });
    }

    /// The wheel's set-up (map0_s00.rs:211-221): its two models named, its place, its starting turn (0xFAE4FE17 as x
    /// and y), its sound flag cleared; on another map nothing.
    #[test]
    fn the_wheel_set_up() {
        with_services(&records("wheel"), |s| {
            let mut w = map_world();
            set_story_flag(&mut w, WHEEL_SOUND_ON);
            maps::init_world_objects(&mut w, s);
            let names: Vec<&str> = w.map.objects.models.iter().map(|m| m.name.as_str()).collect();
            assert_eq!(names, [WHEEL1_H, WHEEL2_H]);
            let st0 = state(&w);
            assert_eq!(st0.wheel_models, [0, 1]);
            assert_eq!(st0.wheel_position, [q12(-268.32), q12(-0.44), q12(245.72)]);
            assert_eq!(st0.wheel_position, [-1099038, -1802, 1006469]);
            assert_eq!(st0.wheel_rotation, [-489, -1308, 0]);
            assert!(!flag(&w, WHEEL_SOUND_ON));
            let mut other = world(map0_s00());
            other.map.name = "map9".into();
            start_state(&mut other);
            maps::init_world_objects(&mut other, s);
            assert!(other.map.objects.models.is_empty());
            assert!(matches!(other.maps, MapState::None));
        });
    }

    /// The map's state made fresh as its file is read (decision MAPOWN): the darkness and the lighter's light -1, the
    /// flicker's periods and depth 64, 48, 64, the timeline -1 and the three camera warps on, as the map's file holds
    /// them; none on another map.
    #[test]
    fn the_start_state() {
        let w = map_world();
        let st0 = state(&w);
        assert_eq!((st0.darkness, st0.lighter_light), (-1, -1));
        assert_eq!((st0.flicker_period_1, st0.flicker_depth, st0.flicker_period_2), (64, 48, 64));
        assert_eq!(st0.cutscene_time, -1);
        assert!(st0.warp_into_alley && st0.warp_alley && st0.warp_after_seen);
        assert_eq!((st0.dimming, st0.footstep_time, st0.light), (0, 0, LightValue::None));
        let mut w = world(map0_s00());
        w.map.name = "map9".into();
        start_state(&mut w);
        assert!(matches!(w.maps, MapState::None));
        assert_eq!(maps::light_value(&w), 0);
    }

    /// The nightmare's message (map0_s00.rs:991): the frame its spoken message 27 asks its first command 4126 (the
    /// alley's voice line 30, whose wait is the sound's, decision MAPOWN (c)); no other frame asks it again.
    #[test]
    fn the_alley_voice_asked_once() {
        with_services(&records("voice"), |s| {
            let mut map = map0_s00();
            map.messages = vec![Message::default(); 39];
            map.messages[27].text = b"~J0(2.8)\tWhat_is_this? ~E ".to_vec();
            let mut w = world(map);
            start_state(&mut w);
            w.text.widths = crate::text::tests::WIDTHS.to_vec();
            w.text.font = Some(engine::draw2d::TexId(1));
            w.sound.requests.recording = true;
            crate::set_play_step(&mut w, 4);
            frame(&mut w, s, |w, s| alley_nightmare(w, s));
            assert_eq!(w.sound.requests.made, vec![4126]);
            assert_eq!(state(&w).nightmare_voice_line, 1);
            for _ in 0..31 {
                frame(&mut w, s, |w, s| alley_nightmare(w, s));
            }
            assert_eq!(w.sound.requests.made, vec![4126], "no other command asked");
        });
    }

    /// The darkness end's 1 metre segment seen from 256 metres south of it (x -270 metres, z -1: inside the map's room
    /// grid, and west of -200 metres where the second part asks it): the game's 32-bit products wrap, both ends'
    /// distances along come out 0, and the game's place along is -1 (maths/geometry.rs `distance_to_segment`).
    #[test]
    fn darkness_end_far_away() {
        use crate::GameData;
        let sine = (0..4096).map(|i| ((i as f64 / 4096.0 * std::f64::consts::TAU).sin() * 4096.0).round() as i16).collect();
        let d = GameData { sine, ..GameData::default() };
        let [a, b] = DARKNESS_END;
        let harry = [q12(-270.0), q12(-1.0)];
        assert!(harry[0] < q12(-200.0));
        assert_eq!(maths::distance_to_segment(&d, harry, [a[0], a[1]], [b[0], b[1]]).1, -1);
    }
}
