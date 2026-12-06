// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The amusement park (map6_s04): the merry-go-round, Monster Cybil's fight on it, Cybil's end or her waking, the Flauros
//! scene and Alessa at the park's end.
//!
//! The story here: Cybil comes at Harry on the merry-go-round and they fight (the cutscene along the PARK track, then the
//! fight under its own camera going round the merry-go-round). Either she dies, or Harry wakes her with the bottle and the
//! parasite leaves her. Later, at the park's end, Harry sees Alessa; he holds up the Flauros, it glows, falls, opens and
//! shoots its beam at her; Dahlia comes. The park itself: the Ferris wheel and the swing ride, the sound of the park.
//!
//! Each event function is a play state's function run once a frame through its steps, as in the other places. The
//! place's values from frame to frame are `State`'s, held in `w.maps`; the code's own constants (the places, the voice
//! commands, the numbers of the Flauros's glow) are named where they are used.
//!
//! Facts: Version 2's maps/map6_s04.rs and Version 1's (their maths, branches, order and values), the place's file on
//! the player's disc (the event table's functions at byte 0x22278: indexes 0 and 1 name none, 2 is empty, 3 to 10 below;
//! the character kinds its header names).
//!
//! Left out, with who decided it (GUARD.md question 3, the console's): the character slots' memory sizes, the work areas
//! the game borrows from file buffers, how the original orders its draws (a glow's blend is what it asks for).
//!
//! Fixed, the original's bug: the Ferris wheel's fifth gondola read the word after its four swings (the first swing's
//! speed) as its tilt; here it hangs still.

mod fight;
mod glow;
mod rides;
mod scenes;

use engine::Services;

use crate::anim::cutscene;
use crate::chars;
use crate::environment::Attachment;
use crate::events::{self, AnimCommand, Walker, set_story_flag, story_flag};
use crate::files::Asked;
use crate::maps::MapState;
use crate::maps::places::{Hook, NONE, Place};
use crate::maths::{self, Vector};
use crate::records::anims::Cutscene;
use crate::{PlayState, World, harry};

pub use glow::Glow;

/// The place's name.
pub const NAME: &str = "map6_s04";

/// The place's row in the place table.
pub const PLACE: Place = Place {
    name: NAME,
    start_state: Some(start_map_state),
    init_world_objects: Some(rides::init_world_objects as Hook),
    update_world_objects: Some(rides::update_world_objects as Hook),
    hand_over: Some(hand_over),
    event: Some(event),
    waits_for_loads: Some(waits_for_loads),
    resume: Some(resume_after_loads),
    characters: CHARACTERS,
    ..NONE
};

/// The kinds the place's header names: the larval stalker (6), the stalker (7, 8, 9), Monster Cybil (24), Dahlia (30, 31),
/// Alessa (34), the Flauros (40), the parasite (43).
const CHARACTERS: &[(i32, chars::Update)] = &[
    (6, chars::Update::LarvalStalker),
    (7, chars::Update::Stalker),
    (8, chars::Update::Stalker),
    (9, chars::Update::Stalker),
    (MONSTER_CYBIL, chars::Update::MonsterCybil),
    (DAHLIA, chars::Update::Dahlia),
    (31, chars::Update::Dahlia),
    (ALESSA, chars::Update::Alessa),
    (FLAUROS_KIND, chars::Update::Flauros),
    (PARASITE, chars::Update::Parasite),
];

const MONSTER_CYBIL: i32 = chars::npc::MONSTER_CYBIL;
const DAHLIA: i32 = chars::npc::DAHLIA;
const ALESSA: i32 = chars::npc::ALESSA;
const FLAUROS_KIND: i32 = 40;
const PARASITE: i32 = 43;

/// `x` in 4096ths, as the game writes it (`x * 4096` in single precision, cut toward zero).
pub(super) const fn q12(x: f32) -> i32 {
    (x * 4096.0) as i32
}

/// `degrees` as an angle (4096 to a turn), the same way.
pub(super) const fn deg(degrees: f32) -> i16 {
    (degrees / 360.0 * 4096.0) as i32 as i16
}

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// Cybil came at Harry on the merry-go-round (441); the fight began (443); the scene of her animation 4 played (445);
/// Cybil dead (447, with 450); Cybil saved (449, with 450); the Flauros scene over (451); the Ferris wheel stopped from
/// 452; Alessa seen (453); the Flauros lying on the ground (454); the merry-go-round turning (455); set in the fight's
/// cutscenes (461, 463); the smoke rises from Cybil (462); the Flauros glows (464); Dahlia comes (465); the game saved on
/// arrival (466); the fight on (467); Alessa's scene over (468).
const CYBIL_CAME: i32 = 441;
const FIGHT_BEGAN: i32 = 443;
const FLAG_445: i32 = 445;
const CYBIL_DEAD: i32 = 447;
const CYBIL_SAVED: i32 = 449;
const FLAG_450: i32 = 450;
const FLAUROS_SCENE_OVER: i32 = 451;
const FLAG_452: i32 = 452;
const ALESSA_SEEN: i32 = 453;
const FLAUROS_LYING: i32 = 454;
const MERRY_GO_ROUND_TURNING: i32 = 455;
const FLAG_461: i32 = 461;
const FLAG_462: i32 = 462;
const FLAG_463: i32 = 463;
const FLAG_464: i32 = 464;
const FLAG_465: i32 = 465;
const SAVED_ON_ARRIVAL: i32 = 466;
const FIGHT_ON: i32 = 467;
const ALESSA_SCENE_OVER: i32 = 468;

// ---- The place's state ----------------------------------------------------------------------------------------------

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The running track: its time (4096ths of a keyframe), -1 none, while it is read and once taken.
    pub cutscene_time: i32,
    pub track_read: Option<Asked>,
    pub track: Option<Cutscene>,
    /// The voice line of the running spoken message.
    pub voice_line: u8,
    /// The fight's camera: how fast it goes round and where, how fast its heading turns and the heading.
    pub orbit_speed: i16,
    pub orbit: i16,
    pub heading: i16,
    pub heading_speed: i16,
    /// The merry-go-round: its angle, how fast it turns, a slow turn added; the chair gone.
    pub turn: i16,
    pub turn_speed: i32,
    pub drift: i16,
    pub chair_gone: bool,
    /// The Ferris wheel: its angle (a turn of 307.2 degrees), its steps, its four gondolas' swing and swing speeds.
    pub wheel_turn: u32,
    pub wheel_steps: u8,
    pub swings: [i32; 4],
    pub swing_speeds: [i32; 4],
    /// The swing ride: its seats' sway and its turn.
    pub ride_sway: i16,
    pub ride_turn: i16,
    /// The park's two sound loops: playing; the first's loudness, how its balance follows, the balance it has.
    pub loops_playing: bool,
    pub loop_loudness: u8,
    pub loop_mode: u8,
    pub loop_balance: i8,
    /// The Flauros scene: the last frame drawn over the picture, Dahlia along her track, the Flauros (0 none, 1 on its
    /// track and lying, 2 the big one along its track, 3 held and glowing), where the beam strikes.
    pub frame_over: bool,
    pub dahlia_on_track: bool,
    pub flauros_state: u8,
    pub beam_target: Vector,
    /// The Flauros's model: its place and turn along its track, its model number.
    pub flauros_at: Vector,
    pub flauros_angles: [i16; 3],
    pub flauros_model: Option<usize>,
    /// The smoke rises from the parasite (else from Cybil).
    pub smoke_from_parasite: bool,
    /// The objects' models.
    pub horses: [usize; 2],
    pub hut: [usize; 3],
    pub fence_post: usize,
    pub rotating_pole: usize,
    pub hub: [usize; 2],
    pub chair: usize,
    pub wheel_back: [usize; 3],
    pub gondolas: [usize; 2],
    pub wheel: usize,
    pub save_point: usize,
    /// The glow and the gathering light.
    pub glow: Glow,
    /// The owner's addition (scenes.rs): the last room's blast at Alessa's throw, with its own random numbers, a copy of
    /// the game's taken as it starts, so the game's own draws are not touched.
    pub air_blast: Option<Box<(crate::maps::places::map7_s03::heat::Blast, maths::Random)>>,
    /// The owner's addition (scenes.rs): the same blast where Harry runs at Alessa again and is struck, its own the same way.
    pub hit_wall: Option<Box<(crate::maps::places::map7_s03::heat::Blast, maths::Random)>>,
    /// The owner's addition (scenes.rs): the light above Alessa while her scene shows her, a light of its own beside the
    /// scene's; none outside that scene.
    pub light_above: Option<Attachment>,
    /// The event waiting for the file queue inside its tick.
    pub loads_wait: Option<AfterLoads>,
}

/// What an event's step does once its wait for the file queue is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterLoads {
    /// The fight's animations and the track in.
    CybilComes,
    /// The fight's animations, the track and Monster Cybil in: the fight restarted.
    RestartFight,
    /// Cybil woken: the track in.
    WakeTrack,
    /// The bottle in Harry's hand.
    WakeBottle,
    /// The Flauros's track in.
    FlaurosTrack,
    /// Alessa's track and Harry's animations in.
    AlessaTrack,
}

impl State {
    /// The values the place has as its file is read.
    pub fn start() -> State {
        State { cutscene_time: -1, ..State::default() }
    }
}

/// What the place draws this step, handed over: the glow, then the air blasts at Alessa's throw and where Harry is struck,
/// and the light above Alessa in her scene (scenes.rs).
fn hand_over(w: &World, scene: &mut engine::scene::Frame) {
    glow::hand_over(w, scene);
    scenes::hand_over_air_blast(w, scene);
    scenes::hand_over_light_above(w, scene);
}

/// The place's state as its file is read.
fn start_map_state() -> MapState {
    MapState::Map6S04(Box::new(State::start()))
}

/// The place's state (made at its start values if the place's file read has not made it).
fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map6S04(_)) {
        w.maps = MapState::Map6S04(Box::new(State::start()));
    }
    match &mut w.maps {
        MapState::Map6S04(state) => state,
        _ => unreachable!(),
    }
}

// ---- Helpers ----------------------------------------------------------------------------------------------------------

fn flag(w: &World, f: i32) -> bool {
    story_flag(w, f)
}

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

/// Back to the automatic camera, with the logical screen's projection.
fn back_to_auto(w: &mut World, warp: bool) {
    let height = w.view.screen.height as i32;
    w.camera.back_to_auto(warp, height);
}

/// A fade by the event command.
fn fade(w: &mut World, command: u32, out: bool, kind: i32, speed: i32) {
    events::screen_fade(w, command, out, kind, speed, false);
}

/// The event's animation command.
fn animate(w: &mut World, who: Walker, state: i32) {
    events::animate(w, AnimCommand::SetState, who, state, false);
}

/// The track's time moved on at `rate` keyframes a second (4.12) from `start` to `end` (4.12), held at the end if
/// `clamp`, the step on at the end if `then_next`.
fn advance(w: &mut World, rate: i32, start: i32, end: i32, clamp: bool, then_next: bool) {
    let time = st(w).cutscene_time;
    let time = events::advance_cutscene_timer(w, time, rate, start, end, clamp, then_next);
    st(w).cutscene_time = time;
}

/// Where track `name` is at `time` (zeros where the track has none, as the game takes them).
fn on_track(w: &mut World, name: &[u8], time: i32) -> (Vector, [i16; 3]) {
    st(w).track.as_ref().and_then(|t| cutscene::character(t, name, time)).unwrap_or_default()
}

/// Harry placed along his track at `time`.
fn place_harry(w: &mut World, time: i32) {
    let (position, rotation) = on_track(w, HERO, time);
    w.harry.position = position;
    w.harry.rotation = rotation;
}

/// The character in place `who` placed along track `name` at `time`.
fn place_on_track(w: &mut World, who: usize, name: &[u8], time: i32) {
    let (position, rotation) = on_track(w, name, time);
    if let Some(c) = w.chars.list.get_mut(who) {
        c.position = position;
        c.rotation = rotation;
    }
}

/// The camera warped along the track at `time`: its projection, its place and what it looks at.
fn camera_along_track(w: &mut World, time: i32) {
    let Some((at, along)) = st(w).track.as_ref().map(|t| (cutscene::camera_at(t, time), crate::camera::Along::track(t, time))) else {
        return;
    };
    w.camera.set_projection(at.projection as i16);
    w.camera.move_along(at.position, None, along);
    w.camera.look_along(at.look_at, None, along);
}

/// A distance on the ground in 1/4096 metre, as the game's helper rounds it.
fn distance_q6(dx: i32, dz: i32) -> i32 {
    let (x, z) = (dx >> 6, dz >> 6);
    (maths::sqrt(x.wrapping_mul(x).wrapping_add(z.wrapping_mul(z)) as u32) as i32) << 6
}

/// The light aimed from `from` at `to`: its pitch from the rise over the level distance, its heading, no roll.
fn aim_light(w: &mut World, from: Vector, to: Vector) {
    let dy = to[1].wrapping_sub(from[1]);
    let level = distance_q6(to[0].wrapping_sub(from[0]), to[2].wrapping_sub(from[2]));
    let pitch = maths::atan2(dy, level).wrapping_neg() as i16;
    let yaw = maths::atan2(to[0].wrapping_sub(from[0]), to[2].wrapping_sub(from[2])) as i16;
    w.environment.attachment.angles = [pitch, yaw, 0];
}

/// The camera warped along its track at the cutscene's time; the light along its track ("LIGHT"), aimed at its target's
/// ("L_INT").
fn camera_and_light_on_track(w: &mut World) {
    let time = st(w).cutscene_time;
    camera_along_track(w, time);
    let (light_at, _) = on_track(w, LIGHT, time);
    w.environment.attachment.place = light_at;
    let (target, _) = on_track(w, LIGHT_TARGET, time);
    aim_light(w, light_at, target);
}

/// The spotlight off Harry, where the scene's script holds it.
fn light_off_harry(w: &mut World) {
    let attachment = &mut w.environment.attachment;
    attachment.bone = None;
    attachment.turn_bone = None;
}

/// The light's strength (4.12).
fn light_strength(w: &mut World, strength: i32) {
    w.environment.attachment.strength = strength as i16;
}

/// The spotlight back to Harry's flashlight at full strength: the lens flare shown, the light on his chest.
fn flashlight_back(w: &mut World) {
    w.environment.flare_off = false;
    w.environment.attachment = Attachment::on_chest();
    w.environment.attachment.strength = q12(1.0) as i16;
}

/// The flashlight on, as the game's scenes turn it on.
fn flashlight_on(w: &mut World) {
    let World { environment, save, .. } = w;
    environment.flashlight_on(&mut save.item_toggles);
}

/// Harry at (25, 100) facing 337.5 degrees and Monster Cybil at (24, 102) facing 157.5 degrees: where the fight starts.
fn place_for_fight(w: &mut World) {
    w.harry.position[0] = q12(25.0);
    w.harry.position[2] = q12(100.0);
    w.harry.rotation[1] = deg(337.5);
    let c = crate::maps::first_character(w);
    c.position[0] = q12(24.0);
    c.position[2] = q12(102.0);
    c.rotation[1] = deg(157.5);
}

/// The tracks' names: Harry's, the light and its target, Monster Cybil's, Alessa's, the parasite's, Dahlia's, the Flauros's
/// and the big Flauros's (the game finds a track by the first four letters).
const HERO: &[u8] = b"HERO";
const LIGHT: &[u8] = b"LIGHT";
const LIGHT_TARGET: &[u8] = b"L_INT";
const CYBIL_TRACK: &[u8] = b"MSB";
const ALESSA_TRACK: &[u8] = b"ARSIA";
const PARASITE_TRACK: &[u8] = b"ICU";
const DAHLIA_TRACK: &[u8] = b"DARIA";
const FLAUROS_TRACK: &[u8] = b"SFLAU";
const BIG_FLAUROS_TRACK: &[u8] = b"BFLAU";

/// The cutscenes.
const PARK_TRACK: &str = "cutscenes/PARK";
const WAKE_TRACK: &str = "cutscenes/AMUSE1";
const FLAUROS_SCENE: &str = "cutscenes/AMUSE2";
const DAHLIA_SCENE: &str = "cutscenes/AMUSE2B";
const ALESSA_SCENE: &str = "cutscenes/LOOKAR";

/// Harry's keyframe sets, by the game's file numbers: the fight's and Alessa's scene's.
const HARRY_FIGHT_ANIMATIONS: i32 = 55;
const HARRY_ALESSA_ANIMATIONS: i32 = 56;

/// Sound tasks: 16 and the end of a cutscene's sounds.
const SOUND_TASK_16: i32 = 16;
const CUTSCENE_SOUNDS_END: i32 = 19;
/// Sounds played at any distance, in the middle, at full loudness.
const FULL_LOUDNESS: i32 = 0xFF;
const EVERYWHERE: i32 = crate::sound::requests::IN_THE_MIDDLE | crate::sound::requests::ANY_DISTANCE;

/// Track `name` asked for.
fn read_track(w: &mut World, s: &mut Services<'_>, name: &str) {
    let asked = w.files.request_record::<Cutscene>(s.loads, name);
    st(w).track_read = Some(asked);
}

/// The track asked for taken once in.
fn take_track(w: &mut World, s: &mut Services<'_>) {
    if let Some(asked) = st(w).track_read.take() {
        let track = s.loads.take::<Cutscene>(asked.load);
        st(w).track = track;
    }
}

/// Kind `kind`'s model asked for with every other character's model freed first.
fn load_alone(w: &mut World, s: &mut Services<'_>, kind: i32) {
    chars::free_models(w, s);
    chars::load_model(w, s, kind);
}

/// An event's step's wait for the file queue inside its tick, then what the step does after it (`then`): false while it
/// waits, and the tick resumes here.
fn wait_for_loads(w: &mut World, s: &mut Services<'_>, then: AfterLoads) -> bool {
    st(w).loads_wait = Some(then);
    after_loads(w, s)
}

fn after_loads(w: &mut World, s: &mut Services<'_>) -> bool {
    loop {
        if !crate::frame::wait_for_loads(w, s) {
            return false;
        }
        chars::finish_loads(w, s);
        if w.files.length() != 0 {
            continue;
        }
        match st(w).loads_wait.take() {
            Some(AfterLoads::CybilComes) => {
                take_track(w, s);
                fight::cybil_comes_set_up(w, s);
            }
            Some(AfterLoads::RestartFight) => {
                take_track(w, s);
                fight::restart_fight_set_up(w);
            }
            Some(AfterLoads::WakeTrack) => {
                take_track(w, s);
                scenes::wake_set_up(w, s);
                st(w).loads_wait = Some(AfterLoads::WakeBottle);
                continue;
            }
            Some(AfterLoads::WakeBottle) => next_step(w),
            Some(AfterLoads::FlaurosTrack) => {
                take_track(w, s);
                scenes::flauros_set_up(w, s);
            }
            Some(AfterLoads::AlessaTrack) => {
                take_track(w, s);
                scenes::alessa_set_up(w, s);
            }
            None => {}
        }
        return true;
    }
}

/// An event waiting for the file queue inside its tick.
pub fn waits_for_loads(w: &World) -> bool {
    matches!(&w.maps, MapState::Map6S04(state) if state.loads_wait.is_some())
}

/// The tick resumed in an event's wait for the file queue: the wait, then the rest of the event's step and of its
/// function. True once the event's function has ended.
pub fn resume_after_loads(w: &mut World, s: &mut Services<'_>) -> bool {
    let wait = st(w).loads_wait;
    if !after_loads(w, s) {
        return false;
    }
    match wait {
        Some(AfterLoads::CybilComes) => fight::cybil_comes_rest(w, s, 0),
        Some(AfterLoads::RestartFight) | None => {}
        Some(AfterLoads::WakeTrack | AfterLoads::WakeBottle) => scenes::wake_rest(w, s, 0),
        Some(AfterLoads::FlaurosTrack) => scenes::flauros_rest(w, s, 0),
        Some(AfterLoads::AlessaTrack) => scenes::alessa_rest(w, s, 0),
    }
    true
}

// ---- The event functions --------------------------------------------------------------------------------------------

/// The place's event function `index` (its place in the file's table of functions).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        3 => fight::cybil_comes(w, s),
        4 => fight::cybil_attacks(w, s),
        5 => fight::restart_fight(w, s),
        6 => fight::cybil_animation_4(w, s),
        7 => fight::cybil_death(w, s),
        8 => scenes::wake_cybil(w, s),
        9 => scenes::flauros_scene(w, s),
        10 => scenes::alessa_seen(w, s),
        _ => {}
    }
}

/// Whether the skip button was pressed this frame (a look at it the X note counts: asked only at a scene's steps the
/// button skips at).
fn skip_pressed(w: &World) -> bool {
    const SKIP: usize = 2;
    crate::xnote::skippable(true);
    let pressed = w.input.pads.first().map(|p| p.pressed).unwrap_or_default();
    pressed.any(w.options.controls[SKIP])
}

/// A story flag set.
fn set_flag(w: &mut World, f: i32) {
    set_story_flag(w, f);
}

/// A story flag cleared.
fn clear_flag(w: &mut World, f: i32) {
    crate::maps::clear_story_flag(w, f);
}

/// Whether `value` is less than `tolerance` from `base`.
fn near(value: i32, base: i32, tolerance: i32) -> bool {
    let d = value.wrapping_sub(base);
    if d >= 0 { d < tolerance } else { base.wrapping_sub(value) < tolerance }
}

#[cfg(test)]
mod skip_tests {
    use super::*;

    /// Each scene of the merry-go-round looks at the skip button in its own steps only, and counts each look (the X
    /// note's hold to skip, `xnote::skippable`, as Version 1's: reference/v1/native/src/maps/map6_s04.rs:1774, :1837,
    /// :2031, :2179, :2406, :2775). (The Flauros scene's steps 59 to 62 need the place's glow: not run here.)
    #[test]
    fn the_scenes_count_their_skip_checks() {
        crate::xnote::counts_only_where_skippable(World::default, &[
            ("cybil_comes", fight::cybil_comes, &[1, 2], &[0, 3]),
            ("cybil_attacks", fight::cybil_attacks, &[2, 7], &[1, 8]),
            ("cybil_death", fight::cybil_death, &[7], &[6, 8]),
            ("wake_cybil", scenes::wake_cybil, &[2, 19, 21, 26], &[1, 20, 22, 27]),
            ("flauros_scene", scenes::flauros_scene, &[4, 58], &[3, 63]),
            ("alessa_seen", scenes::alessa_seen, &[2, 5], &[1, 6]),
        ]);
    }
}
