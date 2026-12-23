// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! Snow and rain, each map's by its own rules (snow_maps.rs: its snow and rain, count, reach, height, drizzle,
//! shelters and rooms; decisions EFFECTS3D, PALETTE).
//!
//! Up to 300 particles (450 on map 7_s03) fall round a place 3 m ahead of the camera: snow first in the list, rain after it, how many of
//! each this frame (`counts`) following the weather, which changes over 512 frames from one setting to the next. Each
//! frame the particles spawn above (a few a frame), fall (snow drifting at random and with the wind, rain straight
//! under its gravity), land on the ground and rest there fading out; where the game draws them, the rules that live
//! there run in the same order (a flake wrapped round skipped a frame, resting ones ending, rain kept out of the
//! map's shelter). The hand-over (`hand_over`) only reads: each snowflake a sprite facing the camera, 4, 3 or 1 lines big by
//! its depth band, its full-colour picture named by its band (decision PALETTE); each falling raindrop a streak between
//! where it was and where it is, its splash a ring on four corners on the ground (decision RINGQUAD), their pictures by
//! depth band (decision RAINPIC); the bands travel as data (`DepthBands`), all added.
//!
//! Facts: the translation's maps/particles.rs:530-617 (the system each frame), :665-669 and :725-727 (map 0_s00's
//! porch), :809-844 (keeping out of a shelter), :846-907 (the weather's change), :910-936 (the wind's sound),
//! :939-946 (the camera's jump), :959-1037 (the start), :1054-1194 (the particles each frame), :1209-1301 (a spawn and
//! its first steps), :1312-1435 (falling), :1450-1478 (resting), :1553-1670 (a snowflake drawn), :1716-1728 (map
//! 0_s00's porch sloping under its roof), :1742-1826 (a raindrop), :1984-2033 (the weather and light mode set).

use engine::scene::{self, Band, Blend, DepthBands, Id, Item, Shape, metres_from_256ths, place_from_256ths, tint_from_bytes};

use super::snow_maps::{Shelter, SnowMap};
use crate::environment::{Fog, View, Weather};
use crate::maths::{Random, Transform, Vector, cos, sin, sqrt};
use crate::records::pictures3d::{RAIN_FAR, SNOW_FAR, SNOW_NEAR, rain_band, snow_band};
use crate::map::meshes::picture;
use crate::{GameData, World};

/// One metre, in 4096ths.
const METRE: i32 = 4096;

/// A step's movement is given per frame at 30 frames a second: scaled by the frame's time over a 30 fps frame's.
const FRAME_30: i32 = 136;

/// The particles most maps have (the map's own: `SnowMap::count`).
pub const COUNT: i32 = 300;

/// How far round the system rain falls, in metres (the diamond |x| + |z|; the snow's is the map's: `snow_range`).
const RAIN_RANGE: i32 = 6;

/// How far ahead of the camera the system is: 3 m.
const AHEAD: i32 = 12288;

/// The rain's gravity, and the drizzle's.
const RAIN_GRAVITY: u16 = 30;
const DRIZZLE_GRAVITY: u16 = 3;

/// The drizzle's streak: an eighth of a metre.
const DRIZZLE_STREAK: i32 = METRE / 8;

/// Map 7_s03's scene drifting past: z per frame's time (in 4096ths of a 30 fps frame's 136).
const SCENE_DRIFT: i32 = 10936;

/// The ground kind map 4_s02 draws its drops on from its other picture page.
const OTHER_PAGE_GROUND: i16 = 5;

/// The most rain fallen the rules count (its splashes full from there).
const RAIN_FALLEN_MOST: i32 = 135000;

/// A particle's state: waiting to spawn, falling; from 2 on, resting on the ground, counting up as it fades.
pub const SPAWN: u8 = 0;
pub const FALLING: u8 = 1;

/// Its kind: snow, light snow, rain, rain landed in water; 240 added: wrapped round this frame (a flake not drawn).
pub const SNOW: u8 = 0;
pub const LIGHT_SNOW: u8 = 1;
pub const RAIN: u8 = 2;
pub const RAIN_IN_WATER: u8 = 3;
pub const WRAPPED: u8 = 240;

/// The ground kind of water.
const WATER: i8 = 11;

/// A particle: where it is (4096ths of a metre, relative to the system's place in x and z; y down, the ground at 0),
/// where it was a step earlier (a raindrop's streak runs between the two), its movement per step, state and kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Particle {
    pub at: Vector,
    pub before: Vector,
    pub movement: [i16; 3],
    pub state: u8,
    pub kind: u8,
}

/// The wind's sound this frame: stopped, started, or following Harry at a loudness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindSound {
    Stop,
    Start,
    Follow(i32),
}

/// What the particles read of the frame.
pub struct Inputs<'a> {
    pub data: &'a GameData,
    pub random: &'a mut Random,
    /// The frame's time (0 while the game is paused).
    pub delta_time: i32,
    /// The camera's place (4096ths of a metre) and heading.
    pub camera: Vector,
    pub heading: i16,
    /// Harry's place and the room he is in.
    pub harry: Vector,
    pub room: i32,
    /// The running map, whose rules the snow and rain keep.
    pub map: SnowMap,
    /// The wind is heard on this map (`SnowMap::wind_heard`, by the save's map).
    pub wind_heard_here: bool,
    /// The snow's and the rain's colours this frame (the light's look).
    pub colours: [[u8; 3]; 2],
    /// The ground's height and kind at x, z.
    pub ground: &'a mut dyn FnMut(i32, i32) -> (i32, i8),
    /// The nightmare is on (the rain red), and the flashlight: what the particles look like this step.
    pub nightmare: bool,
    pub flashlight_on: bool,
    /// The step's tick.
    pub tick: u32,
}

/// What the hand-over must know of a particle this step that its state no longer says: it moved on, it started again
/// elsewhere (drawn where it is, never blended from where it was), or it was skipped (a snowflake wrapped round).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Seen {
    #[default]
    Moved,
    Jumped,
    Skipped,
}

impl Particles {
    /// The values a map's file holds for its snow and rain, as a new map's file takes over: every one at its start
    /// (each place's file carries its own copy of the snow's code and values, read in afresh with the place: all 0 but
    /// plain snow, 1), all but the wind's sound playing and the lighting mode, which the game keeps for the whole
    /// session. The weather's own share is `Weather::take_new_map`.
    pub fn take_new_map(&mut self) {
        let (wind_playing, light_mode) = (self.wind_playing, self.light_mode);
        *self = Particles { wind_playing, light_mode, plain_snow: true, ..Particles::default() };
    }
}

/// The step the particles ran and what they look like in it: the nightmare, the flashlight, and how big the rain's
/// splashes grow (3 to 5, the more rain has fallen).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub tick: u32,
    pub nightmare: bool,
    pub flashlight_on: bool,
    pub length: i32,
}

/// The snow and rain from frame to frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Particles {
    pub parts: Vec<Particle>,
    /// How many snow and rain particles are out.
    pub counts: [i32; 2],
    /// The wind in x and z.
    pub wind: [i32; 2],
    /// The system's place, 3 m ahead of the camera; its y the spawn height.
    pub place: Vector,
    /// Last frame's place in x and z, and the camera's heading and place last frame.
    pub last_place: [i32; 2],
    pub last_heading: i16,
    pub last_camera: Vector,
    /// The camera moved or turned too far since last frame.
    pub camera_jumped: bool,
    /// No time passes this frame.
    pub paused: bool,
    /// The shelter near the camera, where the snow and rain are kept out (the map's own: snow_maps.rs).
    pub shelter: Shelter,
    /// The map whose rules ran this step, and the room and Harry's place they saw (the drawing keeps the flakes out
    /// of the shelter by them, as the game's drawing does in the same step).
    pub map: SnowMap,
    pub room: i32,
    pub harry: Vector,
    /// Map 7_s03's scene drifting past: the time since the system started (4096ths of a 30 fps frame's 136, summed)
    /// and this step's drift in z.
    pub scene_time: i32,
    pub scene_drift: i32,
    /// New snow is plain snow, else light snow.
    pub plain_snow: bool,
    /// Frames into a weather change (512 to the end).
    pub change_time: i32,
    /// The wind's loudness heard (it eases toward `wind_wanted`), and whether its sound plays.
    pub wind_heard: i32,
    pub wind_playing: bool,
    pub rain_gravity: u16,
    /// The weather word (bits 14-15 the rain level, 12-13 the snow kind, 6-11 and 0-5 the spawn codes, the light
    /// mode's shading in the high half) and the setting last asked.
    pub word: u32,
    pub asked: i8,
    /// The lighting mode (1 and 4 dark with fog).
    pub light_mode: i8,
    /// The snow's and the rain's colours.
    pub colours: [[u8; 3]; 2],
    /// Each particle this step, and the step they last ran, for the hand-over.
    pub seen: Vec<Seen>,
    pub shown: Option<Shown>,
    /// Each snowflake's place in x and z last step (absolute), how far the shelter moved it as it was drawn, its height.
    pub flakes_before: Vec<([[i32; 2]; 2], i32)>,
}

impl Default for Particles {
    fn default() -> Particles {
        Particles {
            parts: vec![Particle::default(); COUNT as usize],
            counts: [0; 2],
            wind: [0; 2],
            place: [0; 3],
            last_place: [0; 2],
            last_heading: 0,
            last_camera: [0; 3],
            camera_jumped: false,
            paused: false,
            shelter: Shelter::default(),
            map: SnowMap::default(),
            room: 0,
            harry: [0; 3],
            scene_time: 0,
            scene_drift: 0,
            plain_snow: false,
            change_time: 0,
            wind_heard: 0,
            wind_playing: false,
            rain_gravity: 0,
            word: 0,
            asked: 0,
            light_mode: 0,
            colours: [[0; 3]; 2],
            seen: vec![Seen::default(); COUNT as usize],
            shown: None,
            flakes_before: Vec::new(),
        }
    }
}

/// How far `step` (a movement per 30 fps frame) moves in a frame of `delta_time`.
fn scaled_step(step: i32, delta_time: i32) -> i32 {
    step.wrapping_mul(delta_time) / FRAME_30
}

/// A number in -`n`..=`n` from `rand` (a random draw, 0..32768).
fn wobble(rand: i32, n: i32) -> i32 {
    rand % (2 * n + 1) - n
}

/// A random place (x, z) within the diamond |x| + |z| < `size` metres, from `rand` and two new random numbers (all
/// draws 0..32768): x from `rand` and the first, z within the width left at that x from `rand` and the second.
///
/// The game's rule at the diamond's far corner: when both of x's draws are whole multiples of the diamond's width, x
/// is -`size` metres and no width is left for z; z is then the two draws added as they are (`rand` plus the second).
/// Reachable in play: the random numbers (maths/core.rs:15-19) run through every one of the 2^32 seeds, and from 17
/// of them the snow's frame draw and the next draw are both 0 or 20480 (from seed 2329542278: 0, then 0), as `spawn`
/// takes them; for the rain, with its height draw between, from 14 (2130157641).
#[cfg_attr(feature = "compare", track_caller)]
fn random_place(random: &mut Random, rand: i32, at: &mut Vector, size: i32) {
    let full = size << 12;
    let x = rand % full + random.next_15_bits() % full - full;
    at[0] = x;
    let width = full - x.abs();
    let second = random.next_15_bits();
    at[2] = if width == 0 { rand + second } else { rand % width + second % width - width };
}

/// A snowflake's look by its halved depth: its size in lines, its picture's name and its three corners' places in
/// the picture (decision PALETTE: nearer than 64 the near one, from 256 the far one, between the band depth >> 5).
pub fn flake_band(depth: i32) -> (i32, &'static str, [[f32; 2]; 3]) {
    const NEAR_PLACES: [[f32; 2]; 3] = [[3.0, 112.0], [3.0, 116.0], [7.0, 112.0]];
    const PLACES: [[f32; 2]; 3] = [[0.0, 112.0], [0.0, 115.0], [3.0, 112.0]];
    if depth < 64 {
        (4, SNOW_NEAR, NEAR_PLACES)
    } else if depth >= 256 {
        (1, SNOW_FAR, PLACES)
    } else {
        (3, snow_band(depth >> 5).unwrap_or(SNOW_FAR), PLACES)
    }
}

/// The rain's picture by its halved depth (decision RAINPIC): outside 64-255 the far one, between the band depth >> 5.
pub fn rain_picture(depth: i32) -> &'static str {
    if (64..256).contains(&depth) { rain_band(depth >> 5).unwrap_or(RAIN_FAR) } else { RAIN_FAR }
}

/// The places in the rain's picture of a splash ring's corners (u 16-31, v 112-127), in the ring's corner order a, b,
/// c, d (decision RINGQUAD; the translation's particles.rs:1898-1901).
/// The places in the rain's picture of a streak (u 10-13, v 112-128), the upper end (where the drop was) first.
const STREAK_PLACES: [[f32; 2]; 4] = [[10.0, 112.0], [13.0, 112.0], [10.0, 128.0], [13.0, 128.0]];

const RING_PLACES: [[f32; 2]; 4] = [[16.0, 112.0], [16.0, 127.0], [31.0, 112.0], [31.0, 127.0]];
/// The places of map 4_s02's wide ring on its ground 5 (u 32-47, v 112-127; the translation's particles.rs:1877-1880).
const OTHER_PAGE_RING_PLACES: [[f32; 2]; 4] = [[32.0, 112.0], [32.0, 127.0], [47.0, 112.0], [47.0, 127.0]];

/// How many particles may spawn a step in pass `pass` (0 snow, 1 rain): snow 1 when the map's snow setting
/// (`weather.map_setting`, the world's weather `w.weather`, decision PLAYLOOP) is 1, else 3; rain
/// 10 (the translation's particles.rs:977, :1125).
fn spawn_density(pass: usize, weather: &Weather) -> i32 {
    if pass == 0 { if weather.map_setting == 1 { 1 } else { 3 } } else { 10 }
}

/// A colour faded by a resting step (`step` 2..31): each channel less its `step` 32nds.
fn faded(c: u8, step: u8) -> u8 {
    c.wrapping_sub((c as i32 * step as i32 >> 5) as u8)
}

/// A raindrop's look this step (decision EFFECTS3D): a streak between two places in the world (256ths of a metre;
/// falling: from where it was to where it is; landed in water: up from the surface, the game drawing its lower end a
/// line lower), or its splash on the ground, a ring round it on four corners (the near-left, the far-left, the
/// near-right, the far-right). Each with its colour and its first point's view depth (256ths), by which the game picks
/// the picture's band.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RainLook {
    Streak { ends: [Vector; 2], lower: i32, colour: [u8; 3], depth: i32 },
    Splash { corners: [Vector; 4], colour: [u8; 3], depth: i32 },
}

impl Particles {
    /// The system's view: the place's coordinate system (no turn, at the place) seen by the camera.
    fn system_view(&self, view: &View) -> Transform {
        let at = Transform { rotation: [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]], translation: [self.place[0] >> 4, 0, self.place[2] >> 4] };
        view.view_of(&at)
    }

    /// The weather set at once (`setting`: 0 none, 1 light snow, 2 full snow, 5 light rain, 6 full rain: none windy) and,
    /// unless 127, the lighting mode (2 counts as 3); on a map with rain (`rain`) rain starts as if much had fallen
    /// (elsewhere the rain fallen is kept).
    pub fn set_weather(&mut self, weather: &mut Weather, setting: i8, light_mode: u32, rain: bool) {
        if light_mode != 127 {
            self.light_mode = if light_mode == 2 { 3 } else { light_mode as i8 };
        }
        self.asked = setting;
        if rain {
            weather.rain_fallen = 0;
        }
        let (level, full) = match setting {
            1 => (1, 0),
            2 => (1, 1),
            5 => (2, 0),
            6 => (2, 1),
            _ => (0, 0),
        };
        weather.snowing = level == 1;
        weather.raining = level == 2;
        if rain && level == 2 {
            weather.rain_fallen = 135000;
        }
        if level == 0 {
            self.word = (full * 4096) as u32;
        } else {
            self.word = ((level * 16384) | (full * 4096)) as u32;
            let code = full + 4;
            let shift = (2 - level) * 6;
            self.word |= (code << shift) as u32 | (code << (shift + 3)) as u32;
        }
        self.set_light_mode(weather, self.light_mode as i32);
        weather.rain_level = level;
        weather.snow_kind = full;
    }

    /// The lighting mode, and the snow's and rain's shading it implies in the weather word's high half.
    pub fn set_light_mode(&mut self, weather: &mut Weather, mode: i32) {
        self.light_mode = mode as i8;
        let (lit, foggy, red) = match mode {
            0 | 2 | 3 | 7 | 9 | 11 => (1, 0, 0),
            4 => (0, 1, 0),
            5 | 10 => (1, 1, 0),
            6 | 8 => (1, 0, 1),
            _ => (0, 0, 0),
        };
        let high = (lit | (foggy * 16) | (red << 8)) << 16;
        self.word = (self.word as u16 as i32 | high) as u32;
        weather.setting_word = ((weather.setting_word as i32 & 0xF) as u32 | ((self.word >> 12) & 0x1110)) as u16;
    }

    /// The system each frame, by the map's rules (`f.map`). With `mode` 0 or -1 it starts afresh (-1 also takes the
    /// map's snow setting `map_setting`): the map's first shelter, the rain's gravity (on a map with rain), plain snow
    /// (on a map without rain, and on maps 0_s00 and 6_s00), the weather settled at the word's, the snow already
    /// falling. Otherwise the weather change goes on, the particles move and are drawn, and those past the counts wait
    /// to spawn. Returns the wind's sound this frame, where the wind is heard. `weather` is the world's weather
    /// (`w.weather`, decision PLAYLOOP), the one the room change and the map's weather change write. Map 5_s01 has no
    /// wind across; map 7_s03 never pauses and counts the time since its start.
    pub fn update(&mut self, weather: &mut Weather, f: &mut Inputs<'_>, mode: i32, map_setting: i8) -> Option<WindSound> {
        let map = f.map;
        let sound = f.wind_heard_here.then(|| self.wind_sound());
        if map == SnowMap::Map5S01 {
            self.wind[0] = 0;
        }
        match mode {
            0 | -1 => {
                map.first_shelter(&mut self.shelter, f.room);
                if map.has_rain() {
                    self.rain_gravity = if map.drizzle() { DRIZZLE_GRAVITY } else { RAIN_GRAVITY };
                }
                if !map.has_rain() || matches!(map, SnowMap::Map0S00 | SnowMap::Map6S00) {
                    self.plain_snow = true;
                }
                if mode == -1 {
                    weather.map_setting = map_setting;
                    weather.setting = map_setting;
                }
                self.change_time = 0;
                if map == SnowMap::Map7S03 {
                    self.scene_time = 0;
                }
                self.last_place = [0, 0];
                weather.settled = true;
                weather.setting_word = (self.word >> 12) as u16;
                weather.now = self.word as u16;
                weather.target = self.word as u16;
                self.start(weather, f.random, map);
            }
            _ => {
                if map == SnowMap::Map7S03 {
                    self.paused = false;
                    self.scene_time = self.scene_time.wrapping_add(f.delta_time);
                } else {
                    self.paused = f.delta_time == 0;
                }
                self.colours = f.colours;
                if weather.now != weather.target {
                    self.ease_weather(weather, f.data, map);
                }
                // (In a room where the map's snow does not fall the particles stop where they are: nothing shown.)
                if let Some(length) = self.update_particles(weather, f) {
                    self.shown = Some(Shown { tick: f.tick, nightmare: f.nightmare, flashlight_on: f.flashlight_on, length });
                }
                let out = self.counts[0].wrapping_add(self.counts[1]).max(0);
                for p in self.parts.iter_mut().take(map.count()).skip(out as usize) {
                    p.state = SPAWN;
                }
            }
        }
        self.last_camera = f.camera;
        sound
    }

    /// The wind's wanted loudness: the game's rule is the rain's count, how many rain particles are out (the original
    /// keeps the two as one value, its wind reading the count's second entry, so the wind rises and falls
    /// with the rain; Version 1 the same, reference/v1/native/src/maps/particles.rs:350-415).
    pub fn wind_wanted(&self) -> i32 {
        self.counts[1]
    }

    /// The wind's loudness eases toward the wanted one by 15 a frame; at 0 its sound stops, otherwise it starts and
    /// then follows Harry at a quarter of the loudness as it was before this frame's easing.
    pub fn wind_sound(&mut self) -> WindSound {
        let volume = (self.wind_heard >> 2) as u8 as i32;
        let wanted = self.wind_wanted();
        if self.wind_heard.wrapping_sub(wanted) > 15 {
            self.wind_heard = self.wind_heard.wrapping_sub(15);
        } else if wanted.wrapping_sub(self.wind_heard) > 15 {
            self.wind_heard = self.wind_heard.wrapping_add(15);
        }
        if self.wind_heard == 0 {
            self.wind_playing = false;
            return WindSound::Stop;
        }
        if self.wind_playing {
            WindSound::Follow(volume)
        } else {
            self.wind_playing = true;
            WindSound::Start
        }
    }

    /// A weather change, each frame until it ends: the counts follow the target's spawn codes along a sine; the snow
    /// turns plain once enough is out; after 512 frames the target is the weather and snow and rain are on or off.
    fn ease_weather(&mut self, weather: &mut Weather, data: &GameData, map: SnowMap) {
        let (all, half) = (map.count() as i32, map.count() as i32 / 2);
        if !self.paused {
            self.change_time = self.change_time.wrapping_add(1);
        }
        let t = self.change_time.wrapping_mul(2);
        let rising = (sin(data, 3072 + t).wrapping_mul(half) >> 12) + half;
        let falling = (sin(data, 2048 + t).wrapping_mul(half) >> 12) + half;
        let rain_now = (weather.now as i32 >> 14) as u32;
        let target = weather.target as i32;
        for i in 0..2 {
            let code = (target >> ((1 - i) * 6)) & 0x3F;
            let snow_code = (target >> 6) & 0x3F;
            let count = &mut self.counts[i as usize];
            match code {
                4 | 6 => *count = rising,
                5 | 7 => *count = rising * 2,
                32 | 48 => *count = falling,
                37 | 39 | 53 | 55 => *count = rising + half,
                40 | 56 => *count = falling * 2,
                44 | 46 | 60 | 62 => *count = falling + half,
                0 => *count = 0,
                36 | 38 | 52 | 54 => *count = half,
                45 | 47 | 61 | 63 => *count = all,
                _ => {}
            }
            let count = *count;
            if i == 0 && map.has_snow() {
                if rain_now < 2 && (rain_now != 1 || (target >> 14) < 2) {
                    self.plain_snow = true;
                    continue;
                }
                self.plain_snow = match snow_code {
                    4 | 6 | 32 | 48 => count >= all / 4 + 1,
                    5 | 7 | 40 | 56 => count >= half + 1,
                    _ => true,
                };
            }
        }
        if self.change_time >= 0x200 {
            self.change_time = 0;
            weather.settled = true;
            weather.now = weather.target;
            match (weather.setting_word as i32 & 0xF) >> 2 {
                0 => (weather.snowing, weather.raining) = (false, false),
                1 => (weather.snowing, weather.raining) = (true, false),
                2 => (weather.snowing, weather.raining) = (false, true),
                _ => {}
            }
        }
    }

    /// The camera moved more than 10000 units (about 2.4 m) or turned more than an eighth since last frame.
    fn camera_moved(&self, heading: i16) -> bool {
        let dx = self.place[0].wrapping_sub(self.last_place[0]).wrapping_abs();
        let dz = self.place[2].wrapping_sub(self.last_place[1]).wrapping_abs();
        let distance = sqrt(dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz)) as u32) as i32;
        let turned = (self.last_heading as i32 - heading as i32).abs();
        distance > 10000 || turned > 512
    }

    /// The system started (map `map`'s): every particle waiting, none out; the snow kind sets the wind and how many
    /// spawn a step; then half the map's count of steps of a 30 fps frame are run at once so that the snow is already
    /// falling (light kinds up to half the particles, the others all). On map 1_s06 a flake that lands waits to spawn
    /// again. On a map with rain the wind's loudness starts at the wanted one.
    fn start(&mut self, weather: &Weather, random: &mut Random, map: SnowMap) {
        let (all, half) = (map.count() as i32, map.count() as i32 / 2);
        self.map = map;
        self.parts.resize(map.count(), Particle::default());
        for p in &mut self.parts {
            p.state = SPAWN;
        }
        self.counts = [0, 0];
        let setting = (weather.setting_word as i32 & 0xC) >> 2;
        let density;
        if setting == 1 {
            for p in &mut self.parts {
                p.kind = SNOW;
            }
            density = spawn_density(0, weather);
        } else {
            for p in &mut self.parts {
                p.kind = setting as u8;
            }
            density = if map.drizzle() { 1 } else { spawn_density(1, weather) };
        }
        // (The setting is the rain level, 0 to 2.)
        if setting == 0 || setting > 2 {
            if map.has_rain() {
                self.wind_heard = self.wind_wanted();
            }
            return;
        }
        let snow = weather.setting_word as i32 & 3;
        let pass = (setting - 1) as usize;
        self.wind = if snow >= 2 { [600, 600] } else { [0, 0] };
        self.place[1] = map.spawn_height();
        let light = snow == 0 || snow == 2;
        let per_step = if light { 1 } else { 2 };
        for _ in 0..half {
            let mut spawned = 0;
            let mut rand = random.next_15_bits();
            self.counts[pass] = self.counts[pass].wrapping_add(per_step).clamp(0, if light { half } else { all });
            for i in 0..self.counts[pass] as usize {
                match self.parts[i].state {
                    SPAWN => {
                        if spawned < density {
                            spawned += 1;
                            self.spawn(pass, i, random, rand);
                        }
                    }
                    FALLING => {
                        self.first_steps(pass, i, random, &mut rand);
                        let p = &mut self.parts[i];
                        if p.at[1] == 0 {
                            p.state = if map == SnowMap::Map1S06 { SPAWN } else { p.state.wrapping_add(1) };
                        }
                    }
                    _ => {
                        let p = &mut self.parts[i];
                        p.state = p.state.wrapping_add(1);
                        if p.state >= 16 {
                            p.state = SPAWN;
                        }
                    }
                }
            }
        }
        if map.has_rain() {
            self.wind_heard = self.wind_wanted();
        }
    }

    /// Particle `i` spawns (pass 0 snow, 1 rain, on a map with them): snow (plain or light) at the spawn height,
    /// falling straight, within the map's snow range; rain 0-2 m below it, faster, its streak from the spawn height
    /// (the drizzle slower, its streak 1/8 m), within 6 m. A pass the map has no particles for only counts the step.
    fn spawn(&mut self, pass: usize, i: usize, random: &mut Random, rand: i32) {
        let (plain, height, map) = (self.plain_snow, self.place[1], self.map);
        let p = &mut self.parts[i];
        if pass == 0 && map.has_snow() {
            p.kind = if plain { SNOW } else { LIGHT_SNOW };
            p.at[1] = height;
            p.movement = [0, 100, 0];
            random_place(random, rand, &mut p.at, map.snow_range());
            p.before = [0, 0, 0];
        } else if pass == 1 && map.has_rain() {
            p.kind = RAIN;
            let below = random.next_15_bits() % 3 * 4096;
            p.at[1] = height.wrapping_add(below);
            if map.drizzle() {
                p.before[1] = p.at[1].wrapping_sub(DRIZZLE_STREAK);
                p.movement[1] = 37;
            } else {
                p.before[1] = height;
                p.movement[1] = 150;
            }
            random_place(random, rand, &mut p.at, RAIN_RANGE);
            p.before[0] = p.at[0];
            p.before[2] = p.at[2];
        }
        p.state = p.state.wrapping_add(1);
    }

    /// A particle's steps at the start (a 30 fps frame each): a snowflake drifts a random amount sideways and falls;
    /// a raindrop falls faster each step under the rain's gravity, keeping where it was for its streak. Neither goes
    /// below the ground. `rand` gets the next random number.
    fn first_steps(&mut self, pass: usize, i: usize, random: &mut Random, rand: &mut i32) {
        let (gravity, map) = (self.rain_gravity as i16, self.map);
        let p = &mut self.parts[i];
        if pass == 0 && map.has_snow() {
            p.movement[0] = p.movement[0].wrapping_add((*rand % 15 - 7) as i16);
            *rand = random.next_15_bits();
            p.movement[2] = p.movement[2].wrapping_add((*rand % 15 - 7) as i16);
            p.movement[1] = p.movement[1].wrapping_add((*rand % 5 - 1) as i16);
            let step = (p.movement[1] as i32 >> 1) << 2;
            p.at[1] = p.at[1].wrapping_add(scaled_step(step, FRAME_30));
        } else if pass == 1 && map.has_rain() {
            p.before = [p.at[0], p.at[1].wrapping_sub(p.movement[1] as i32), p.at[2]];
            p.movement[1] = p.movement[1].wrapping_add(gravity);
            let step = (p.movement[1] as i32) << 2;
            p.at[1] = p.at[1].wrapping_add(scaled_step(step, FRAME_30));
        }
        if p.at[1] >= 0 {
            p.at[1] = 0;
        }
    }

    /// The particles each frame: the system's place 3 m ahead of the camera, the wind easing up to 200-800 with
    /// gusts or down to calm, the map's shelter by where Harry is (in a room where the map's snow does not fall
    /// nothing more happens: none returned); then per pass (snow, rain) every particle out spawns (a few a frame),
    /// falls, or rests and drifts with the camera; then the rules where the game draws them, in its order. Returns how
    /// big the rain's splashes grow this step (larger the more has fallen).
    fn update_particles(&mut self, weather: &mut Weather, f: &mut Inputs<'_>) -> Option<i32> {
        let map = f.map;
        let rain_length = if !map.has_rain() {
            0
        } else if weather.rain_fallen < 27000 {
            3
        } else if weather.rain_fallen < 135000 {
            4
        } else {
            5
        };
        let heading = f.heading as i32;
        self.place[0] = f.camera[0].wrapping_add(sin(f.data, heading).wrapping_mul(AHEAD) >> 12);
        self.place[2] = f.camera[2].wrapping_add(cos(f.data, heading).wrapping_mul(AHEAD) >> 12);
        self.place[1] = map.spawn_height();
        let here = [self.place[0], self.place[2]];
        if self.last_place == [0, 0] {
            self.last_place = here;
        }
        self.camera_jumped = self.camera_moved(f.heading);
        let mut rand = f.random.next_15_bits();
        if weather.snow_kind >= 2 {
            // Windy: up to 200, then gusts (z held from 20, the original's).
            for (c, low) in [(0, 200), (1, 20)] {
                if self.wind[c] < 200 {
                    self.wind[c] += 1;
                } else {
                    self.wind[c] = self.wind[c].wrapping_add(wobble(f.random.next_15_bits(), 8)).clamp(low, 800);
                }
            }
        } else {
            for w in &mut self.wind {
                if *w != 0 {
                    *w = w.wrapping_sub(1);
                }
            }
        }
        (self.map, self.room, self.harry) = (f.map, f.room, f.harry);
        if !f.map.shelter_now(&mut self.shelter, f.room, f.harry) {
            return None;
        }
        self.seen.clear();
        self.seen.resize(self.parts.len(), Seen::Moved);
        // (One count of spawns this frame for both passes; a pass the map has no particles for keeps the density it
        // had: none, or the snow's.)
        let mut spawned = 0;
        let mut density = 0;
        let mut first = 0usize;
        if map == SnowMap::Map7S03 {
            self.scene_drift = f.delta_time.wrapping_mul(SCENE_DRIFT) / 4096;
        }
        for pass in 0..2 {
            if pass == 0 && map.has_snow() {
                density = spawn_density(0, weather);
            } else if pass == 1 && map.has_rain() {
                density = if map.drizzle() { 1 } else { spawn_density(1, weather) };
            }
            let end = first.wrapping_add(self.counts[pass].max(0) as usize).min(self.parts.len());
            for i in first..end {
                let p = &mut self.parts[i];
                p.kind = (p.kind as i32 % 0xF0) as u8;
                if pass == 0 {
                    if map.has_snow() && p.kind >= 2 {
                        p.state = SPAWN;
                        p.kind = SNOW;
                    }
                } else if map.has_rain() && (p.kind < 2 || p.kind > 3) {
                    p.state = SPAWN;
                    p.kind = RAIN;
                }
                if self.paused {
                    continue;
                }
                match self.parts[i].state {
                    SPAWN => {
                        if spawned < density {
                            spawned += 1;
                            self.spawn(pass, i, f.random, rand);
                        }
                    }
                    FALLING => self.fall(pass, i, f, &mut rand, weather.lift),
                    _ => {
                        let p = &mut self.parts[i];
                        p.state = p.state.wrapping_add(1);
                        if p.state < 32 {
                            self.rest(pass, i, weather.snow_kind);
                        } else if map.rain_lingers() {
                            self.linger(i, f.delta_time);
                        }
                    }
                }
            }
            first = first.wrapping_add(self.counts[pass].max(0) as usize);
        }
        let mut first = 0usize;
        for pass in 0..2 {
            if pass != 0 && map.has_rain() {
                weather.rain_fallen = weather.rain_fallen.wrapping_add(self.counts[1]).clamp(0, RAIN_FALLEN_MOST);
            }
            let end = first.wrapping_add(self.counts[pass].max(0) as usize).min(self.parts.len());
            for i in first..end {
                if pass == 0 && map.has_snow() {
                    self.settle_snowflake(i);
                } else if pass == 1 && map.has_rain() {
                    self.settle_raindrop(i);
                }
            }
            first = first.wrapping_add(self.counts[pass].max(0) as usize);
        }
        self.mark_flakes_moved_out();
        self.last_place = here;
        self.last_heading = f.heading;
        Some(rain_length)
    }

    /// Marks the snowflakes that the shelter moves elsewhere this step, or lets back: drawn where they are, never blended
    /// from where they were. The game mirrors a flake inside a shelter across one of its edges (`keep_flake_out`, the
    /// drawing's alone). A flake that comes in over that edge goes on from it: its mirrored place moves by no more than
    /// twice what the flake itself moves, and at the street's porch, whose edge slopes a quarter of the height
    /// (`keep_flake_out`), by half its fall besides. One that comes in over another edge, or is inside as the shelter changes, stands
    /// metres away at once: blended, it flew across the picture (35 a second in the drawbridge's room).
    fn mark_flakes_moved_out(&mut self) {
        let snow = (self.counts[0].max(0) as usize).min(self.parts.len());
        let out = self.map.flakes_kept_out() && self.shelter.kind != 0;
        self.flakes_before.resize(self.parts.len(), ([[0; 2]; 2], 0));
        for i in 0..snow {
            let at = self.parts[i].at;
            let mut kept = at;
            if out {
                self.map.keep_flake_out(&self.shelter, self.place, &mut kept, self.harry[0], self.room);
            }
            let flake = [at[0].wrapping_add(self.place[0]), at[2].wrapping_add(self.place[2])];
            let moved = [kept[0].wrapping_sub(at[0]), kept[2].wrapping_sub(at[2])];
            let ([before, moved_before], height) = std::mem::replace(&mut self.flakes_before[i], ([flake, moved], at[1]));
            let fell = at[1].wrapping_sub(height).unsigned_abs();
            let far = |a: [i32; 2], b: [i32; 2]| (0..2).map(|k| a[k].wrapping_sub(b[k]).unsigned_abs()).max().unwrap_or(0);
            // (A 256th of a metre for the edge test's own rounding.)
            if self.seen[i] == Seen::Moved && far(moved, moved_before) > 2 * far(flake, before) + fell / 2 + 16 {
                self.seen[i] = Seen::Jumped;
            }
        }
    }

    /// A falling particle each frame (pass 0 snow, 1 rain, on a map with them). Snow: plain snow drifts at random,
    /// light snow falls by the wind's lift and the amount of snow; it moves with the wind and against the system's own
    /// move (on map 7_s03 also with the scene's drift), wraps round the diamond of the map's snow range (or starts
    /// again at random if the camera jumped), and lands on the ground below (within 0.2 m of 0 counts as 0; on map
    /// 1_s06 it spawns again instead; on map 7_s03 it lands at 0 without looking). Rain: falls under gravity with the
    /// wind and against the camera's move (the drizzle against the system's, its streak 1/8 m), keeps its streak,
    /// wraps round the 6 m diamond, and on the ground notes the ground's kind (in water it splashes: its streak 96
    /// units up).
    fn fall(&mut self, pass: usize, i: usize, f: &mut Inputs<'_>, rand: &mut i32, lift: i32) {
        let moved_x = self.last_place[0].wrapping_sub(self.place[0]);
        let moved_z = self.last_place[1].wrapping_sub(self.place[2]);
        let (wind, place, delta, map, drift) = (self.wind, self.place, f.delta_time, self.map, self.scene_drift);
        let (snow_out, jumped, gravity) = (self.counts[0], self.camera_jumped, self.rain_gravity as i16);
        let p = &mut self.parts[i];
        if pass == 0 && map.has_snow() {
            if p.kind == SNOW {
                p.movement[0] = p.movement[0].wrapping_add(wobble(*rand, 7) as i16);
                *rand = f.random.next_15_bits();
                p.movement[2] = p.movement[2].wrapping_add(wobble(*rand, 7) as i16);
                p.movement[1] = p.movement[1].wrapping_add((*rand % 5 - 1) as i16);
            } else {
                let r = f.random.next_15_bits();
                let fall = 12i32.wrapping_sub(lift).wrapping_sub(lift << 1).wrapping_sub(snow_out >> 4) + wobble(r, 2);
                p.movement[1] = p.movement[1].wrapping_add(fall as i16);
                p.movement[1] = (p.movement[1] as i32).clamp(5, 1000) as i16;
            }
            let step_x = ((p.movement[0] as i32) << 2).wrapping_add(wind[0]).wrapping_add(moved_x);
            p.at[0] = p.at[0].wrapping_add(scaled_step(step_x, delta));
            let step_y = (p.movement[1] as i32 >> 1) << 2;
            p.at[1] = p.at[1].wrapping_add(scaled_step(step_y, delta));
            let step_z = ((p.movement[2] as i32) << 2).wrapping_add(wind[1]).wrapping_add(moved_z);
            p.at[2] = p.at[2].wrapping_add(scaled_step(step_z, delta));
            if map == SnowMap::Map7S03 {
                p.at[2] = p.at[2].wrapping_add(moved_z.wrapping_sub(drift as i16 as i32));
            }
            let range = map.snow_range();
            if p.at[0].wrapping_abs().wrapping_add(p.at[2].wrapping_abs()) > range << 12 {
                if jumped {
                    random_place(f.random, *rand, &mut p.at, range);
                    self.seen[i] = Seen::Jumped;
                } else {
                    p.at[0] = p.at[0].wrapping_neg();
                    p.at[2] = p.at[2].wrapping_neg();
                    p.kind = p.kind.wrapping_add(WRAPPED);
                }
            }
            if p.at[1] >= 0 {
                if map == SnowMap::Map7S03 {
                    p.at[1] = 0;
                    p.movement[1] = 0;
                    p.state = p.state.wrapping_add(1);
                    return;
                }
                let (height, _) = (f.ground)(p.at[0].wrapping_add(place[0]), p.at[2].wrapping_add(place[2]));
                if p.at[1] >= height {
                    if map == SnowMap::Map1S06 {
                        p.state = SPAWN;
                        return;
                    }
                    p.at[1] = height;
                    if height < 0 && height > -819 {
                        p.at[1] = 0;
                    }
                    p.movement[1] = 0;
                    p.state = p.state.wrapping_add(1);
                }
            }
        } else if pass == 1 && map.has_rain() {
            let (dx, dz) = if map.drizzle() {
                (moved_x, moved_z)
            } else {
                p.before = [p.at[0], p.at[1].wrapping_sub(p.movement[1] as i32), p.at[2]];
                (self.last_camera[0].wrapping_sub(f.camera[0]), self.last_camera[2].wrapping_sub(f.camera[2]))
            };
            p.at[0] = p.at[0].wrapping_add(scaled_step(wind[0].wrapping_add(dx), delta));
            p.movement[1] = p.movement[1].wrapping_add(gravity);
            let step_y = (p.movement[1] as i32) << 2;
            p.at[1] = p.at[1].wrapping_add(scaled_step(step_y, delta));
            if map.drizzle() {
                p.before[1] = p.at[1].wrapping_sub(DRIZZLE_STREAK);
            }
            p.at[2] = p.at[2].wrapping_add(scaled_step(wind[1].wrapping_add(dz), delta));
            if map.drizzle() {
                p.before[0] = p.at[0];
                p.before[2] = p.at[2];
            }
            if jumped {
                p.before[0] = p.at[0];
                p.before[2] = p.at[2];
            }
            if p.at[0].wrapping_abs().wrapping_add(p.at[2].wrapping_abs()) > RAIN_RANGE * 4096 {
                self.seen[i] = Seen::Jumped;
                if jumped {
                    random_place(f.random, *rand, &mut p.at, RAIN_RANGE);
                    p.before[0] = p.at[0];
                    p.before[2] = p.at[2];
                } else {
                    // Wrapped round: the streak keeps its offset from the drop.
                    for c in [0, 2] {
                        p.before[c] = p.before[c].wrapping_sub(p.at[c]);
                        p.at[c] = p.at[c].wrapping_neg();
                        p.before[c] = p.before[c].wrapping_add(p.at[c]);
                    }
                }
            }
            if p.at[1] >= 0 {
                let (height, kind) = (f.ground)(p.at[0].wrapping_add(place[0]), p.at[2].wrapping_add(place[2]));
                p.at[1] = height;
                p.movement[0] = kind as i16;
                if kind == WATER {
                    p.kind = RAIN_IN_WATER;
                    p.before = [p.at[0], p.at[1].wrapping_sub(96), p.at[2]];
                }
                p.movement[2] = 0;
                p.movement[1] = 0;
                p.state = p.state.wrapping_add(1);
            }
        }
    }

    /// A resting particle drifts against the system's move (on map 7_s03 also with the scene's drift; windy snow of
    /// kind 3 with the wind); unless a shelter is near (on the maps that keep theirs: `rests_by_shelter`) it spawns
    /// again once outside its diamond (the map's snow range, a metre more for rain). A splash in water follows its drop.
    fn rest(&mut self, pass: usize, i: usize, snow_kind: i32) {
        let moved = [self.last_place[0].wrapping_sub(self.place[0]), self.last_place[1].wrapping_sub(self.place[2])];
        let (map, drift) = (self.map, self.scene_drift);
        let (wind, sheltered) = (self.wind, map.rests_by_shelter() && self.shelter.kind != 0);
        let p = &mut self.parts[i];
        p.at[0] = p.at[0].wrapping_add(moved[0]);
        p.at[2] = p.at[2].wrapping_add(moved[1]);
        if map == SnowMap::Map7S03 {
            p.at[2] = p.at[2].wrapping_add(moved[1].wrapping_sub(drift as i16 as i32));
        }
        if pass == 0 && map.has_snow() && snow_kind == 3 {
            p.at[0] = p.at[0].wrapping_add(wind[0] >> 4);
            p.at[2] = p.at[2].wrapping_add(wind[1] >> 4);
        }
        if sheltered {
            return;
        }
        let size = (pass as i32 + map.snow_range()) << 12;
        let x = p.at[0].wrapping_abs();
        let z = p.at[2];
        let reach = if z >= 0 { x.wrapping_add(z) } else { x.wrapping_sub(z) };
        if reach > size {
            p.state = SPAWN;
        }
        if p.kind == RAIN_IN_WATER || p.kind == WRAPPED + RAIN_IN_WATER {
            p.before[0] = p.at[0];
            p.before[2] = p.at[2];
        }
    }

    /// A raindrop that has rested its 32 steps (on the maps where rain lingers: `rain_lingers`) drifts on against the
    /// system's move, falling slowly as a short streak (1/32 m), until it is outside the 6 m diamond and spawns again.
    fn linger(&mut self, i: usize, delta: i32) {
        let moved = [self.last_place[0].wrapping_sub(self.place[0]), self.last_place[1].wrapping_sub(self.place[2])];
        let p = &mut self.parts[i];
        p.before[1] = p.at[1].wrapping_sub(p.movement[1] as i32);
        p.at[0] = p.at[0].wrapping_add(scaled_step(moved[0], delta));
        p.movement[1] = p.movement[1].wrapping_add((METRE / 1000) as i16);
        p.at[1] = p.at[1].wrapping_add(scaled_step((p.movement[1] as i32) << 2, delta));
        p.before[1] = p.at[1].wrapping_sub(METRE / 32);
        p.at[2] = p.at[2].wrapping_add(scaled_step(moved[1], delta));
        p.before[0] = p.at[0];
        p.before[2] = p.at[2];
        if p.at[0].wrapping_abs().wrapping_add(p.at[2].wrapping_abs()) > RAIN_RANGE * METRE {
            p.state = SPAWN;
        }
    }

    /// A place `at` (relative to the system's place, 4096ths of a metre) in the world as the game draws it: the
    /// system's place and the particle's, each in 256ths of a metre (the particle's in 16 bits, as the game keeps it).
    fn world_place(&self, at: Vector) -> Vector {
        let point = at.map(|c| (c >> 4) as i16 as i32);
        [(self.place[0] >> 4).wrapping_add(point[0]), point[1], (self.place[2] >> 4).wrapping_add(point[2])]
    }

    /// A place `at` (relative to the system's place) seen from the camera through the system's view `view`: its
    /// view-space point (256ths of a metre) and its view depth, none behind the eye.
    fn seen(view: &Transform, at: Vector) -> (Vector, i32) {
        let point = at.map(|c| (c >> 4) as i16 as i32);
        let v = view.apply(point);
        (v, v[2].max(0))
    }

    /// Snowflake `i`'s rules where the game draws it: one wrapped round this step is skipped and its kind put back (and
    /// at step 31 it ends); a resting one ends at step 31. Run for each flake out, in order, after they all moved.
    pub fn settle_snowflake(&mut self, i: usize) {
        let p = &mut self.parts[i];
        if p.kind >= WRAPPED {
            p.kind = p.kind.wrapping_add(16);
            if p.state >= 31 {
                p.state = SPAWN;
            }
            self.seen[i] = Seen::Skipped;
            return;
        }
        if p.state != SPAWN && p.state >= 31 {
            p.state = SPAWN;
        }
    }

    /// Snowflake `i`'s look this step: its place (kept out of the map's shelter), its colour the snow's (darker in the dark
    /// modes by the fog at its depth), fading as it rests; none when skipped, waiting, or nearer than the game draws.
    pub fn snow_look(&self, i: usize, view: &Transform, fog: &Fog) -> Option<SnowLook> {
        let p = self.parts[i];
        if self.seen[i] == Seen::Skipped || p.state == SPAWN {
            return None;
        }
        let mut at = p.at;
        if self.map.flakes_kept_out() && self.shelter.kind != 0 {
            self.map.keep_flake_out(&self.shelter, self.place, &mut at, self.harry[0], self.room);
            at[1] = p.at[1];
        }
        let (_, depth) = Self::seen(view, at);
        let mut colour = self.colours[0];
        if matches!(self.light_mode, 1 | 4) {
            let v = (colour[0] as i32 - (fog.at(depth >> 2) as i32 >> 2)) as u8;
            colour = [v, v, v];
        }
        if p.state >= 2 {
            colour = colour.map(|c| faded(c, p.state));
        }
        (depth >> 3 > NEAREST).then_some(SnowLook { at: self.world_place(at), depth, colour })
    }

    /// How much nearer than its depth (256ths of a metre) a snowflake is laid in the game's order, in metres, where its
    /// map moves it there (Version 1's particles.rs:1651-1667: the table entry it is linked at): under a shelter of kind
    /// 2, 256 entries (8 m) farther, but on maps 1_s00 and 6_s00; on map 7_s03 after 7 seconds of its scene, at entry 64
    /// (2 m) when farther. (A flake the far move took past the table's end was not drawn: the table's size, not kept.)
    fn flake_ordered_nearer(&self, depth: i32) -> Option<f32> {
        match self.map {
            SnowMap::Map1S00 | SnowMap::Map6S00 => None,
            SnowMap::Map7S03 => (depth >> 3 > 64 && self.scene_time > 7 * METRE).then(|| metres_from_256ths(depth) - 2.0),
            _ => (self.shelter.kind == 2).then_some(-8.0),
        }
    }

    /// Raindrop `i`'s rules where the game draws it: on the maps that keep their rain out (`rain_kept_out`) kept out
    /// of the shelter's first edge (one that would fall in it spawns again);
    /// a splash ends at step 17, a drop in water at step 49. Run for each drop out, in order, after they all moved.
    pub fn settle_raindrop(&mut self, i: usize) {
        if self.parts[i].state != SPAWN && self.map.rain_kept_out() && self.shelter.kind != 0 {
            let mut kept = self.parts[i].at;
            kept[1] = -1;
            SnowMap::keep_drop_out(&self.shelter, self.place, &mut kept);
            let p = &mut self.parts[i];
            p.at[0] = kept[0];
            p.at[2] = kept[2];
            if kept[1] == 0 {
                p.state = SPAWN;
                return;
            }
        }
        let other_page = self.on_other_page(i);
        let p = &mut self.parts[i];
        if matches!(p.state, SPAWN | FALLING) {
            return;
        }
        let ends = if !matches!(p.kind, RAIN | 242) {
            49
        } else if other_page {
            25
        } else {
            17
        };
        if p.state >= ends {
            p.state = SPAWN;
        }
    }

    /// Raindrop `i` is one of map 4_s02's on its ground 5: the game draws its streak and its wide ring from its other
    /// page, taking light away (page 0x4C) where every other drop adds (the translation's particles.rs:1757, 1809-1813,
    /// 1874-1880; landed in water it adds, as every drop's streak there does).
    pub fn on_other_page(&self, i: usize) -> bool {
        self.map == SnowMap::Map4S02 && self.parts[i].movement[0] == OTHER_PAGE_GROUND
    }

    /// Raindrop `i`'s look this step (`length` 3 to 5 the more rain has fallen). Falling: its streak from where it was
    /// to where it is, its colour the rain's (by the fog in the dark modes; red in the nightmare). Landed: a splash, a
    /// ring growing over 16 steps (`length` scales it), fading (a little redder in the nightmare; in light modes 2 and
    /// 6 redder with the flashlight); in water a short streak up from the surface fading out. None when waiting, or
    /// nearer than the game draws.
    pub fn rain_look(&self, i: usize, view: &Transform, fog: &Fog, shown: &Shown) -> Option<RainLook> {
        let p = self.parts[i];
        let drawn = |depth: i32| depth >> 3 > NEAREST;
        let other_page = self.on_other_page(i);
        match p.state {
            SPAWN => return None,
            FALLING => {
                let (_, depth) = Self::seen(view, p.before);
                let rain = self.colours[1];
                let brighter = |c: [u8; 3]| c.map(|v| ((v as i32 * 3) >> 1) as u8);
                let colour = if matches!(self.light_mode, 1 | 4) {
                    let v = (rain[0] as i32 - (fog.at(depth >> 2) as i32 >> 5)) as u8;
                    [v, v, v]
                } else if self.map.drizzle() {
                    brighter(rain)
                } else {
                    rain
                };
                // Map 4_s02's drops on its ground 5: two thirds as red and green.
                let other = |c: [u8; 3]| if other_page { [(c[0] as i32 * 2 / 3) as u8, (c[1] as i32 * 2 / 3) as u8, c[2]] } else { c };
                let colour = if shown.nightmare { [18, 8, 8] } else { other(colour) };
                let ends = [self.world_place(p.before), self.world_place(p.at)];
                return drawn(depth).then_some(RainLook::Streak { ends, lower: 0, colour, depth });
            }
            _ => {}
        }
        let step = p.state as i32;
        if matches!(p.kind, RAIN | 242) && other_page {
            // Map 4_s02's drops on its ground 5: a wide ring, grey, fading from step 9 to 24.
            let size = 0xA3;
            let [x, y, z] = p.at;
            let (near, far, left, right) = (z.wrapping_sub(size), z.wrapping_add(size), x.wrapping_sub(size), x.wrapping_add(size));
            let (_, depth) = Self::seen(view, [left, y, near]);
            let corners = [[left, y, near], [left, y, far], [right, y, near], [right, y, far]].map(|c| self.world_place(c));
            let grey = if step >= 9 { (0x40 - (step - 8) * 4) as u8 } else { 0x40 };
            return drawn(depth).then_some(RainLook::Splash { corners, colour: [grey; 3], depth });
        }
        if matches!(p.kind, RAIN | 242) {
            let size = step.wrapping_shl(shown.length as u32);
            // (No ground under it.)
            if p.at[1] == i32::MAX {
                return None;
            }
            let [x, y, z] = p.at;
            let (near, far, left, right) = (z.wrapping_sub(size), z.wrapping_add(size), x.wrapping_sub(size), x.wrapping_add(size));
            let (_, depth) = Self::seen(view, [left, y, near]);
            let corners = [[left, y, near], [left, y, far], [right, y, near], [right, y, far]].map(|c| self.world_place(c));
            let shade = 0x80 - size.wrapping_shr((shown.length - 3) as u32);
            let r = if matches!(self.light_mode, 2 | 6) && shown.flashlight_on { (shade * 2) as u8 } else { shade as u8 };
            let fade = |c: u8| c.wrapping_sub(((c as u32 * step as u32) as i32 >> 4) as u8);
            let (r, gb) = (fade(r), fade(shade as u8));
            let r = if shown.nightmare { r.wrapping_add(10) } else { r };
            return drawn(depth).then_some(RainLook::Splash { corners, colour: [r, gb, gb], depth });
        }
        // Landed in water: a short streak up from it, fading out.
        let shade = if p.state < 31 { step } else { 0x20 };
        let (_, depth) = Self::seen(view, p.before);
        let ends = [self.world_place(p.before), self.world_place(p.at)];
        let colour = [shade as u8, shade as u8, (shade + 24) as u8];
        drawn(depth).then_some(RainLook::Streak { ends, lower: 1, colour, depth })
    }
}

/// A snowflake's look this step: its place in the world (256ths of a metre), its view depth (256ths) and colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnowLook {
    pub at: Vector,
    pub depth: i32,
    pub colour: [u8; 3],
}

/// The game's nearest particle: a view depth in eighths of 256ths over 32 (about a metre).
const NEAREST: i32 = 32;

/// The depth rule of the snow (decision PALETTE): before 2 m the near picture 4 lines big, each metre on to 8 m its
/// band's 3 lines big, from 8 m the far one, a line; the near flake from its own texels (`flake_band`).
fn snow_bands() -> DepthBands {
    let (near, rest) = (Some(flake_places(0)), Some(flake_places((NEAREST * 2) << 3)));
    let mut bands = vec![Band { from: 0.0, picture: picture(SNOW_NEAR), lines: 4.0, places: near }];
    bands.extend((2..8).map(|b| Band { from: b as f32, picture: picture(snow_band(b).unwrap_or(SNOW_FAR)), lines: 3.0, places: rest }));
    bands.push(Band { from: 8.0, picture: picture(SNOW_FAR), lines: 1.0, places: rest });
    DepthBands { bands }
}

/// The depth rule of the rain (decision RAINPIC): a line wide, the far picture before 2 m and from 8 m, each metre
/// between its band's.
fn rain_bands() -> DepthBands {
    let mut bands = vec![Band { from: 0.0, picture: picture(RAIN_FAR), lines: 1.0, places: None }];
    bands.extend((2..8).map(|b| Band { from: b as f32, picture: picture(rain_band(b).unwrap_or(RAIN_FAR)), lines: 1.0, places: None }));
    bands.push(Band { from: 8.0, picture: picture(RAIN_FAR), lines: 1.0, places: None });
    DepthBands { bands }
}

/// The band's sprite places of a snowflake at view depth `depth` (256ths): the triangle's texels as a square, its
/// corners top left, top right, bottom left, bottom right.
fn flake_places(depth: i32) -> [[f32; 2]; 4] {
    let (_, _, [a, below, right]) = flake_band(depth >> 3);
    [a, right, below, [right[0], below[1]]]
}

/// The snow and rain handed over on a step whose rules ran them (the translation's particles.rs:1553-1826 drawing):
/// each snowflake out a sprite facing the camera, each raindrop a streak and each splash a decal on the ground, added
/// (map 4_s02's drops on its ground 5 subtracted: `on_other_page`), dithered, in the particles' order; their pictures
/// and sizes by the game's depth bands.
pub fn hand_over(w: &World, scene: &mut scene::Frame) {
    let p = &w.effects.particles;
    let Some(shown) = p.shown.filter(|s| s.tick == w.clock.ticks) else { return };
    let view = p.system_view(&w.view);
    let fog = &w.light.fog;
    let distance = w.view.distance.max(1) as f32;
    let item = |kind: u16, i: usize, shape: Shape, name: &str, colour: [u8; 3], bands: DepthBands, blend: Blend| Item {
        id: Id::of(kind, i as u64),
        shape,
        picture: picture(name),
        colour: tint_from_bytes(colour),
        blend,
        dither: true,
        mark: None,
        bands: Some(bands),
        lit: false,
        nearer: 0.0,
        ordered_at: None,
        ordered_nearer: None,
        layer: 0,
        cut: p.seen[i] == Seen::Jumped,
        flame: false,
        light: None,
    };
    let (snow, rain) = (snow_bands(), rain_bands());
    let mut first = 0usize;
    for pass in 0..2 {
        let end = first.wrapping_add(p.counts[pass].max(0) as usize).min(p.parts.len());
        for i in first..end {
            if pass == 0 {
                let Some(look) = p.snow_look(i, &view, fog) else { continue };
                let (lines, name, _) = flake_band(look.depth >> 3);
                let side = metres_from_256ths(look.depth) * lines as f32 / distance;
                let shape = Shape::Sprite { place: place_from_256ths(look.at), size: [side, side], places: flake_places(look.depth), from_corner: true };
                let it = item(super::ids::SNOW, i, shape, name, look.colour, snow.clone(), Blend::Add);
                scene.hand_item(Item { ordered_nearer: p.flake_ordered_nearer(look.depth), ..it });
            } else {
                let Some(look) = p.rain_look(i, &view, fog, &shown) else { continue };
                // Map 4_s02's drops on its ground 5 take light away, the ring from its own texels (a streak up from
                // water adds, as everywhere); every other drop adds.
                let other_page = p.on_other_page(i) && !matches!(look, RainLook::Streak { lower: 1, .. });
                let blend = if other_page { Blend::Subtract } else { Blend::Add };
                let ring_places = if other_page { OTHER_PAGE_RING_PLACES } else { RING_PLACES };
                let (shape, colour, depth) = match look {
                    RainLook::Streak { ends: [from, to], colour, depth, .. } => {
                        let width = metres_from_256ths(depth) / distance;
                        (Shape::Streak { from: place_from_256ths(from), to: place_from_256ths(to), width, places: STREAK_PLACES, colours: [[128; 3]; 2] }, colour, depth)
                    }
                    RainLook::Splash { corners, colour, depth } => {
                        (Shape::Decal { corners: corners.map(place_from_256ths), places: ring_places }, colour, depth)
                    }
                };
                scene.hand_item(item(super::ids::RAIN, i, shape, rain_picture(depth >> 3), colour, rain.clone(), blend));
            }
        }
        first = first.wrapping_add(p.counts[pass].max(0) as usize);
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    /// The snow already falling when map 0_s00 starts, as the original starts it on the opening's street (plain
    /// snow, three flakes a step; measured where the original starts it): from the seed the game
    /// holds there (121240026), the 150 steps draw 20444 random numbers and leave 1764652454, all 300 particles out,
    /// 226 falling, 48 waiting and 26 resting, each where the original puts it.
    /// A snowflake's place in the game's order: 8 m farther under a shelter of kind 2 (not on maps 1_s00 and 6_s00);
    /// on map 7_s03 after 7 seconds of its scene at 2 m when farther; elsewhere at its depth.
    #[test]
    fn a_flakes_place_in_the_order() {
        let at = |map: SnowMap, shelter: u8, time: i32, depth: i32| {
            let mut p = Particles { map, scene_time: time, ..Particles::default() };
            p.shelter.kind = shelter;
            p.flake_ordered_nearer(depth)
        };
        assert_eq!(at(SnowMap::Map0S02, 2, 0, 1024), Some(-8.0));
        assert_eq!(at(SnowMap::Map0S02, 1, 0, 1024), None);
        assert_eq!(at(SnowMap::Map6S00, 2, 0, 1024), None);
        assert_eq!(at(SnowMap::Map7S03, 0, 7 * METRE + 1, 1280), Some(3.0));
        assert_eq!(at(SnowMap::Map7S03, 0, 7 * METRE + 1, 512), None);
        assert_eq!(at(SnowMap::Map7S03, 0, 7 * METRE, 1280), None);
    }

    #[test]
    fn the_snow_starts_as_the_originals() {
        let mut p = Particles { plain_snow: true, ..Particles::default() };
        let weather = Weather { setting_word: 5, map_setting: 0, ..Default::default() };
        let mut random = Random { seed: 121_240_026 };
        p.start(&weather, &mut random, SnowMap::Map0S00);
        assert_eq!((random.seed, p.counts), (1_764_652_454, [300, 0]));
        let flake = |at: Vector, movement: [i16; 3]| Particle { at, before: [0; 3], movement, state: FALLING, kind: SNOW };
        assert_eq!(p.parts[0], flake([3098, -11808, 8691], [-1, 151, 17]));
        assert_eq!(p.parts[1], flake([4461, -12632, -9266], [17, 138, -26]));
        assert_eq!(p.parts[2], flake([-12432, -10772, -732], [-29, 169, 38]));
        assert_eq!(p.parts[150], flake([-4619, -5320, 6412], [2, 159, 5]));
        let count = |f: &dyn Fn(u8) -> bool| p.parts.iter().filter(|q| f(q.state)).count();
        assert_eq!((count(&|s| s == FALLING), count(&|s| s == SPAWN), count(&|s| s >= 2)), (226, 48, 26));
    }

    /// The far corner's rule: from seed 2329542278 the snow's frame draw and its next draw are both 0, x lands on
    /// -5 m and z is the two draws added (0 plus the third draw), unreduced.
    #[test]
    fn random_place_at_the_far_corner() {
        let mut random = Random { seed: 2_329_542_278 };
        let rand = random.next_15_bits();
        assert_eq!(rand, 0);
        let mut after = random.clone();
        after.next_15_bits();
        let second = after.next_15_bits();
        let mut at = [0; 3];
        random_place(&mut random, rand, &mut at, 5);
        assert_eq!((at[0], at[2]), (-(5 << 12), rand + second));
    }

    /// Runs the particles' step inputs with the camera at the origin looking along z.
    fn with_inputs<R>(run: impl FnOnce(&mut Inputs<'_>) -> R) -> R {
        let data = GameData::default();
        let mut random = Random::default();
        let mut ground = |_: i32, _: i32| (0, 0i8);
        let mut f = Inputs {
            data: &data,
            random: &mut random,
            delta_time: FRAME_30,
            camera: [0; 3],
            heading: 0,
            harry: [0; 3],
            room: 0,
            map: SnowMap::Map0S00,
            wind_heard_here: true,
            colours: [[128, 128, 128], [60, 70, 80]],
            ground: &mut ground,
            nightmare: false,
            flashlight_on: false,
            tick: 0,
        };
        run(&mut f)
    }

    /// The camera at the origin looking along z and the system's place at the origin: a particle's view-space point is
    /// its place in 16ths (its x and z; y by the picture's aspect).
    fn camera() -> View {
        let mut view = View::default();
        view.set_camera(Transform { rotation: [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]], translation: [0; 3] });
        view
    }

    /// The step this test hands over: tick 0, the length 3, no nightmare, no flashlight.
    const SHOWN: Shown = Shown { tick: 0, nightmare: false, flashlight_on: false, length: 3 };

    /// Particles `p` handed over as the step's (`shown`), the first `snow` of them snow and the next `rain` rain,
    /// with the camera at the origin looking along z.
    fn handed(mut p: Particles, snow: i32, rain: i32, shown: Shown) -> Vec<Item> {
        let mut w = World { view: camera(), ..World::default() };
        p.counts = [snow, rain];
        p.shown = Some(shown);
        w.effects.particles = p;
        let mut frame = scene::Frame::default();
        hand_over(&w, &mut frame);
        frame.items
    }

    fn snow(at: Vector, state: u8) -> Particles {
        let mut p = Particles { colours: [[128, 128, 128], [60, 70, 80]], ..Particles::default() };
        p.parts[0] = Particle { at, state, kind: SNOW, ..Particle::default() };
        p
    }

    /// The flake at view depth `z` (in 16ths) handed over after its rules ran.
    fn flake_at(z: i32, state: u8) -> (Vec<Item>, Particles) {
        let mut p = snow([16, -4096, z * 16], state);
        p.settle_snowflake(0);
        (handed(p.clone(), 1, 0, SHOWN), p)
    }

    /// The sprite of the only item.
    fn sprite(items: &[Item]) -> ([f32; 3], [f32; 2], [[f32; 2]; 4]) {
        let [item] = items else { panic!("one item, not {}", items.len()) };
        let Shape::Sprite { place, size, places, .. } = item.shape else { panic!() };
        (place, size, places)
    }

    #[test]
    fn a_flakes_size_picture_and_place_by_depth() {
        // Near: view depth 320, its halved depth (320 / 4 / 2) 40: 4 lines, the near picture's u 3-7 (its triangle's
        // square); the flake where the game puts it, its size 4 lines at that depth; the bands as data.
        let (items, _) = flake_at(320, FALLING);
        let item = &items[0];
        assert_eq!((item.id, item.blend, item.dither, item.mark, item.cut), (Id::of(super::super::ids::SNOW, 0), Blend::Add, true, None, false));
        assert_eq!((item.picture.as_str().trim_start_matches("pictures3d/"), item.colour, item.bands.as_ref()), ("snow_near", tint_from_bytes([128; 3]), Some(&snow_bands())));
        let (place, size, places) = sprite(&items);
        assert_eq!(place, place_from_256ths([1, -256, 320]));
        let side = metres_from_256ths(320) * 4.0 / 224.0;
        assert_eq!(size, [side, side]);
        assert_eq!(places, [[3.0, 112.0], [7.0, 112.0], [3.0, 116.0], [7.0, 116.0]]);
        // Between: view depth 800, halved 100, band 100 >> 5 = 3: 3 lines from u 0-3.
        let (items, _) = flake_at(800, FALLING);
        assert_eq!(items[0].picture.as_str().trim_start_matches("pictures3d/"), "snow_band_3");
        assert_eq!(sprite(&items).2, [[0.0, 112.0], [3.0, 112.0], [0.0, 115.0], [3.0, 115.0]]);
        // Far: view depth 2400, halved 300: a line, the far picture; past the game's old last entry too.
        assert_eq!(flake_at(2400, FALLING).0[0].picture.as_str().trim_start_matches("pictures3d/"), "snow_far");
        assert_eq!(flake_at(2047 * 8, FALLING).0[0].picture.as_str().trim_start_matches("pictures3d/"), "snow_far");
        // Too near (halved depth 32): not drawn.
        assert!(flake_at(256, FALLING).0.is_empty());
        // The bands: from 2 m each metre its band, from 8 m the far one.
        let bands = snow_bands();
        assert_eq!([0.5, 1.9, 2.0, 3.5, 7.9, 8.0, 40.0].map(|d| bands.at(d).unwrap().picture.as_str().trim_start_matches("pictures3d/").to_string()), [
            "snow_near", "snow_near", "snow_band_2", "snow_band_3", "snow_band_7", "snow_far", "snow_far"
        ]);
        assert_eq!([1.0, 2.0, 8.0].map(|d| bands.at(d).unwrap().lines), [4.0, 3.0, 1.0]);
    }

    #[test]
    fn a_resting_flake_fades() {
        // Step 10: each channel less 10 32nds, 128 - 40.
        let (items, p) = flake_at(800, 10);
        assert_eq!(items[0].colour, tint_from_bytes([88; 3]));
        assert_eq!(p.parts[0].state, 10);
        // Step 31: it ends, waiting to spawn, not drawn.
        let (items, p) = flake_at(800, 31);
        assert!(items.is_empty());
        assert_eq!(p.parts[0].state, SPAWN);
        // Wrapped round this step: skipped, its kind back (240 + 16 is 0 again).
        let mut p = snow([16, -4096, 12800], FALLING);
        p.parts[0].kind = WRAPPED;
        p.settle_snowflake(0);
        assert_eq!((p.parts[0].kind, p.seen[0]), (SNOW, Seen::Skipped));
        assert!(handed(p, 1, 0, SHOWN).is_empty());
    }

    #[test]
    fn a_raindrops_streak() {
        let view = Particles::default().system_view(&camera());
        let fog = Fog::default();
        let mut p = Particles { colours: [[128; 3], [60, 70, 80]], ..Particles::default() };
        p.parts[0] = Particle { at: [32, -8192, 16000], before: [32, -10592, 16000], state: FALLING, kind: RAIN, ..Particle::default() };
        p.settle_raindrop(0);
        // From where it was to where it is (256ths), its depth where it was: 1000.
        let streak = RainLook::Streak { ends: [[2, -662, 1000], [2, -512, 1000]], lower: 0, colour: [60, 70, 80], depth: 1000 };
        assert_eq!(p.rain_look(0, &view, &fog, &SHOWN), Some(streak));
        // Red in the nightmare.
        let Some(RainLook::Streak { colour, .. }) = p.rain_look(0, &view, &fog, &Shown { nightmare: true, ..SHOWN }) else { panic!() };
        assert_eq!(colour, [18, 8, 8]);
        // A splash 4 steps after landing, the length 3: a ring 32 units round, shaded 128 - 32, less its 4 16ths: 96 - 24.
        p.parts[0] = Particle { at: [0, 0, 16000], state: 4, kind: RAIN, ..Particle::default() };
        p.settle_raindrop(0);
        let Some(RainLook::Splash { corners, colour, depth }) = p.rain_look(0, &view, &fog, &SHOWN) else { panic!() };
        assert_eq!((corners[0], corners[3], depth), ([-2, 0, 998], [2, 0, 1002], 998));
        assert_eq!(colour, [72, 72, 72]);
        // In light mode 2 with the flashlight on, the splash's red is twice the shade (the game's switch): 192 less
        // its 4 16ths is 144.
        p.light_mode = 2;
        let Some(RainLook::Splash { colour, .. }) = p.rain_look(0, &view, &fog, &Shown { flashlight_on: true, ..SHOWN }) else { panic!() };
        assert_eq!(colour, [144, 72, 72]);
        p.light_mode = 0;
        // Its ring ends at step 17.
        p.parts[0].state = 17;
        p.settle_raindrop(0);
        assert_eq!(p.parts[0].state, SPAWN);
        assert_eq!(p.rain_look(0, &view, &fog, &SHOWN), None);
    }

    #[test]
    fn a_streaks_picture_and_width_by_depth() {
        // A falling drop whose streak starts at view depth `z` (in 16ths).
        let streak_at = |z: i32, nightmare: bool| {
            let mut p = Particles { colours: [[128; 3], [60, 70, 80]], ..Particles::default() };
            p.parts[0] = Particle { at: [32, -8192, z * 16], before: [32, -10592, z * 16], state: FALLING, kind: RAIN, ..Particle::default() };
            handed(p, 0, 1, Shown { nightmare, ..SHOWN })
        };
        // Halved depth 40 (outside 64-255): the far picture, a line wide at its depth, added.
        let items = streak_at(320, false);
        let [item] = items.as_slice() else { panic!() };
        assert_eq!((item.id, item.blend, item.dither, item.picture.as_str().trim_start_matches("pictures3d/")), (Id::of(super::super::ids::RAIN, 0), Blend::Add, true, "rain_far"));
        assert_eq!((item.colour, item.bands.as_ref()), (tint_from_bytes([60, 70, 80]), Some(&rain_bands())));
        let Shape::Streak { from, to, width, .. } = item.shape else { panic!() };
        assert_eq!((from, to), (place_from_256ths([2, -662, 320]), place_from_256ths([2, -512, 320])));
        assert_eq!(width, metres_from_256ths(320) / 224.0);
        // Halved depth 100: band 100 >> 5 = 3. Halved depth 300: the far picture again.
        assert_eq!(streak_at(800, false)[0].picture.as_str().trim_start_matches("pictures3d/"), "rain_band_3");
        assert_eq!(streak_at(2400, false)[0].picture.as_str().trim_start_matches("pictures3d/"), "rain_far");
        // The nightmare drop: the same picture in (18, 8, 8).
        let items = streak_at(800, true);
        assert_eq!((items[0].picture.as_str().trim_start_matches("pictures3d/"), items[0].colour), ("rain_band_3", tint_from_bytes([18, 8, 8])));
        // Too near (halved depth 32): not drawn.
        assert!(streak_at(256, false).is_empty());
        // Every band's name.
        assert_eq!([63, 64, 95, 96, 255, 256].map(rain_picture), ["rain_far", "rain_band_2", "rain_band_2", "rain_band_3", "rain_band_7", "rain_far"]);
    }

    #[test]
    fn a_drop_in_water_streaks_up_a_line_lower() {
        // Landed in water, step 10: shaded (10, 10, 34), from the surface up, the game's lower end a line lower.
        let view = Particles::default().system_view(&camera());
        let mut p = Particles::default();
        p.parts[0] = Particle { at: [0, -1536, 12800], before: [0, 0, 12800], state: 10, kind: RAIN_IN_WATER, ..Particle::default() };
        p.settle_raindrop(0);
        let look = p.rain_look(0, &view, &Fog::default(), &SHOWN);
        assert_eq!(look, Some(RainLook::Streak { ends: [[0, 0, 800], [0, -96, 800]], lower: 1, colour: [10, 10, 34], depth: 800 }));
        assert_eq!(handed(p, 0, 1, SHOWN)[0].picture.as_str().trim_start_matches("pictures3d/"), "rain_band_3");
    }

    #[test]
    fn a_splash_ring_is_a_decal_on_its_four_corners() {
        // A splash 4 steps after landing, the length 3, at view depth 1000: a ring 32 units round on its corners a, b,
        // c, d (left near, left far, right near, right far), its picture by a's depth band, from u 16-31.
        let ring = |nightmare: bool| {
            let mut p = Particles::default();
            p.parts[0] = Particle { at: [0, 0, 16000], state: 4, kind: RAIN, ..Particle::default() };
            handed(p, 0, 1, Shown { nightmare, ..SHOWN })
        };
        let items = ring(false);
        let [item] = items.as_slice() else { panic!() };
        assert_eq!((item.blend, item.picture.as_str().trim_start_matches("pictures3d/")), (Blend::Add, "rain_band_3"));
        let Shape::Decal { corners, places } = item.shape else { panic!() };
        assert_eq!(corners, [[-2, 0, 998], [-2, 0, 1002], [2, 0, 998], [2, 0, 1002]].map(place_from_256ths));
        assert_eq!(places, [[16.0, 112.0], [16.0, 127.0], [31.0, 112.0], [31.0, 127.0]]);
        // Shaded 128 - 32 = 96, less its 4 16ths: 72; in the nightmare its red 10 more.
        assert_eq!(item.colour, tint_from_bytes([72; 3]));
        assert_eq!(ring(true)[0].colour, tint_from_bytes([82, 72, 72]));
    }

    /// Map 4_s02's drops on its ground 5 take light away, from the game's other page: the falling streak (two thirds
    /// as red and green) and the wide grey ring, its texels from u 32-47; elsewhere, or on other ground, they add.
    #[test]
    fn map4_s02s_drops_on_ground_5_subtract() {
        let drop = |map: SnowMap, ground: i16, state: u8, before: Vector| {
            let mut p = Particles { map, colours: [[128; 3], [60, 72, 80]], ..Particles::default() };
            p.parts[0] = Particle { at: [0, 0, 16000], before, state, kind: RAIN, ..Particle::default() };
            p.parts[0].movement[0] = ground;
            handed(p, 0, 1, SHOWN)
        };
        let falling = drop(SnowMap::Map4S02, OTHER_PAGE_GROUND, FALLING, [0, -2400, 16000]);
        assert_eq!(falling[0].blend, Blend::Subtract);
        assert!(matches!(falling[0].shape, Shape::Streak { places: STREAK_PLACES, .. }));
        let ring = drop(SnowMap::Map4S02, OTHER_PAGE_GROUND, 4, [0, 0, 16000]);
        assert_eq!((ring[0].blend, ring[0].colour), (Blend::Subtract, tint_from_bytes([0x40; 3])));
        let Shape::Decal { places, .. } = ring[0].shape else { panic!() };
        assert_eq!(places, [[32.0, 112.0], [32.0, 127.0], [47.0, 112.0], [47.0, 127.0]]);
        assert_eq!(drop(SnowMap::Map4S02, 4, 4, [0, 0, 16000])[0].blend, Blend::Add);
        assert_eq!(drop(SnowMap::default(), OTHER_PAGE_GROUND, FALLING, [0, -2400, 16000])[0].blend, Blend::Add);
    }

    /// A drop that started again elsewhere this step (wrapped round its diamond, or placed anew as the camera jumped)
    /// is drawn where it is, never blended from where it was; a step the particles did not run hands nothing over.
    #[test]
    fn a_drop_started_again_is_cut() {
        let mut p = Particles::default();
        p.parts[0] = Particle { at: [32, -8192, 16000], before: [32, -10592, 16000], state: FALLING, kind: RAIN, ..Particle::default() };
        assert!(!handed(p.clone(), 0, 1, SHOWN)[0].cut);
        p.seen[0] = Seen::Jumped;
        assert!(handed(p.clone(), 0, 1, SHOWN)[0].cut);
        let mut w = World::default();
        w.effects.particles = Particles { counts: [0, 1], shown: Some(SHOWN), ..p };
        w.clock.ticks = 1;
        let mut frame = scene::Frame::default();
        hand_over(&w, &mut frame);
        assert!(frame.items.is_empty());
    }


    /// A flake that drifts under a shelter over the edge it is mirrored across goes on from it, blended; one that comes in
    /// over another edge stands metres away at once, and one that is inside as the shelter comes or goes too: each is cut.
    #[test]
    fn a_flake_the_shelter_moves_elsewhere_is_cut() {
        let m = |v: f32| (v * 4096.0) as i32;
        // Three edges in a row (map 5_s01's way): inside only past all three; mirrored across the last one's line, x = 4 m.
        let corners = [[0.0, 0.0], [4.0, 0.0], [0.0, 8.0], [0.0, 0.0], [4.0, 0.0], [4.0, 8.0]];
        let mut p = Particles { counts: [1, 0], map: SnowMap::Map5S01, seen: vec![Seen::Moved; COUNT as usize], ..Particles::default() };
        p.shelter.kind = 1;
        for (c, [x, z]) in p.shelter.corners.iter_mut().zip(corners) {
            *c = [m(x), 0, m(z)];
        }
        let mut step = |p: &mut Particles, x: f32, z: f32| {
            p.parts[0].at = [m(x), -m(1.0), m(z)];
            p.seen[0] = Seen::Moved;
            p.mark_flakes_moved_out();
            let mut at = p.parts[0].at;
            p.map.keep_flake_out(&p.shelter, p.place, &mut at, 0, 0);
            (p.seen[0], if p.shelter.kind == 0 { x } else { at[0] as f32 / 4096.0 })
        };
        let (_, start) = step(&mut p, 2.0, -0.02);
        assert_eq!(start, 2.0, "outside, before the first edge");
        let (seen, x) = step(&mut p, 2.0, 0.02);
        assert_eq!((seen, x), (Seen::Jumped, 6.0), "in over the first edge: 4 m away, across the last one");
        assert_eq!(step(&mut p, 2.0, 0.06), (Seen::Moved, 6.0), "and goes on there");
        step(&mut p, 3.99, 1.0);
        let (seen, x) = step(&mut p, 4.01, 1.0);
        assert!(seen == Seen::Moved && (x - 4.01).abs() < 0.01, "out over the edge it is mirrored across: {seen:?} {x}");
        // The street's porch: its edge slopes with the height, so the mirrored place of a flake that only falls moves too.
        let mut porch = Particles { counts: [1, 0], map: SnowMap::Map0S00, seen: vec![Seen::Moved; COUNT as usize], ..Particles::default() };
        porch.shelter.set_porch();
        for fall in 0..30 {
            porch.parts[0].at = [m(5.0), fall * m(0.05) - m(3.0), m(213.0)];
            porch.seen[0] = Seen::Moved;
            porch.mark_flakes_moved_out();
            let mut kept = porch.parts[0].at;
            porch.map.keep_flake_out(&porch.shelter, porch.place, &mut kept, 0, 3);
            assert!(kept[2] != porch.parts[0].at[2] || kept[0] != porch.parts[0].at[0], "under the porch, moved out");
            assert!(fall == 0 || porch.seen[0] == Seen::Moved, "falling on, step {fall}");
        }
        step(&mut p, 2.0, 2.0);
        p.shelter.kind = 0;
        assert_eq!(step(&mut p, 2.0, 2.0), (Seen::Jumped, 2.0), "the shelter gone");
    }

    /// Snow falling as the map starts it, then a change to full rain (6) eased over its 512 steps, then on: every
    /// step the rules ran hands over flakes and drops that are out that step, and by the end the change has settled. A
    /// step the rules did not run hands nothing over.
    #[test]
    fn a_change_from_snow_to_rain_settles() {
        let sine = (0..4096).map(|i| ((i as f64 / 4096.0 * std::f64::consts::TAU).sin() * 4096.0).round() as i16).collect();
        let data = GameData { sine, ..GameData::default() };
        let mut w = World { view: camera(), ..World::default() };
        w.weather = Weather { setting_word: 5, map_setting: 2, ..Default::default() };
        let mut random = Random { seed: 121_240_026 };
        let mut ground = |_: i32, _: i32| (0, 0i8);
        let colours = [[48; 3], [14, 14, 30]];
        for step in 0..900u32 {
            let mode = if step == 0 { -1 } else { 1 };
            if step == 100 {
                assert!(w.weather.change(6, true, true));
            }
            let mut f = Inputs {
                data: &data,
                random: &mut random,
                delta_time: FRAME_30,
                camera: [step as i32 * 256, 0, 211 * METRE],
                heading: 0,
                harry: [0, 0, 212 * METRE],
                room: if step < 400 { 3 } else { 4 },
                map: SnowMap::Map0S00,
                wind_heard_here: true,
                colours,
                ground: &mut ground,
                nightmare: false,
                flashlight_on: true,
                tick: step,
            };
            w.effects.particles.update(&mut w.weather, &mut f, mode, 2);
            w.clock.ticks = step;
            let mut frame = scene::Frame::default();
            hand_over(&w, &mut frame);
            let p = &w.effects.particles;
            if step == 0 {
                assert!(frame.items.is_empty(), "the start runs no step");
                continue;
            }
            // Each item is a particle out this step: a flake in the snow's share of the list, or a drop after it.
            for (k, item) in frame.items.iter().enumerate() {
                let (kind, i) = ((item.id.0 >> 48) as u16, (item.id.0 & 0xFFFF) as i32);
                let snow = kind == super::super::ids::SNOW;
                assert!(snow || kind == super::super::ids::RAIN, "step {step} item {k}");
                assert_eq!(snow, i < p.counts[0], "step {step} item {k}");
                assert!(i < p.counts[0] + p.counts[1], "step {step} item {k}");
            }
        }
        // By then the change has settled: full rain (kind 1), all 300 drops out, the wind easing down.
        assert_eq!((w.weather.snow_kind, w.effects.particles.counts), (1, [0, 300]));
        // A step the rules did not run: nothing.
        w.clock.ticks += 1;
        let mut frame = scene::Frame::default();
        hand_over(&w, &mut frame);
        assert_eq!(frame.items.len(), 0);
    }

    #[test]
    fn the_snows_density_reads_the_scenes_weather() {
        let mut weather = Weather::default();
        let mut p = Particles::default();
        // Started with the map's snow setting 1 (mode -1): written into the world's weather, one flake a step.
        with_inputs(|f| p.update(&mut weather, f, -1, 1));
        assert_eq!((weather.map_setting, weather.setting), (1, 1));
        assert_eq!(spawn_density(0, &weather), 1);
        // Any other snow setting there: three a step; rain ten whatever the setting.
        weather.map_setting = 2;
        assert_eq!((spawn_density(0, &weather), spawn_density(1, &weather)), (3, 10));
    }

    /// Each map's own count, reach and height: map 7_s03 starts 450 particles, all out with full snow; map 1_s06's
    /// flakes spawn within 6 m (the diamond) and 10 m up.
    #[test]
    fn each_maps_count_reach_and_height() {
        let full_snow = Weather { setting_word: 5, map_setting: 2, ..Default::default() };
        let mut p = Particles { plain_snow: true, ..Particles::default() };
        p.start(&full_snow, &mut Random { seed: 121_240_026 }, SnowMap::Map7S03);
        assert_eq!((p.parts.len(), p.counts), (450, [450, 0]));
        assert_eq!((SnowMap::Map7S03.snow_range(), SnowMap::Map7S03.spawn_height()), (8, -6 * METRE));
        let mut p = Particles { plain_snow: true, ..Particles::default() };
        p.start(&full_snow, &mut Random { seed: 121_240_026 }, SnowMap::Map1S06);
        assert_eq!(p.parts.len(), 300);
        assert!(p.parts.iter().filter(|q| q.state != SPAWN).all(|q| q.at[0].abs() + q.at[2].abs() <= 6 << 12));
        assert!(p.parts.iter().any(|q| q.at[0].abs() + q.at[2].abs() > 5 << 12), "some past the usual 5 m");
        assert!(p.parts.iter().any(|q| q.at[1] < -6 * METRE), "some above the usual 6 m");
        // On map 1_s06 a flake that lands waits to spawn again: none rests.
        assert!(p.parts.iter().all(|q| q.state < 2));
    }

    /// A map without rain (the café's, 0_s01): its rain pass spawns none (each waiting drop only counts its step), no
    /// rain is counted as fallen, and the wind is not heard there. A map with the drizzle (5_s00): a drop spawns with
    /// a streak of an eighth of a metre, falling slowly.
    #[test]
    fn rain_only_where_the_map_has_it() {
        let mut weather = Weather { setting_word: 9, map_setting: 5, ..Default::default() };
        let mut p = Particles { counts: [0, 50], ..Particles::default() };
        let sound = with_inputs(|f| {
            f.map = SnowMap::Map0S01;
            f.wind_heard_here = SnowMap::Map0S01.wind_heard(1);
            p.update(&mut weather, f, 1, 5)
        });
        assert_eq!(sound, None, "the wind is not heard on map 0_s01");
        assert!(p.parts[..50].iter().all(|q| q.kind != RAIN && q.state <= FALLING), "no drop spawned");
        assert_eq!(weather.rain_fallen, 0);
        let mut p = Particles { counts: [0, 50], rain_gravity: DRIZZLE_GRAVITY, ..Particles::default() };
        p.parts.iter_mut().for_each(|q| q.kind = RAIN);
        with_inputs(|f| {
            f.map = SnowMap::Map5S00;
            p.update(&mut weather, f, 1, 5)
        });
        let drops: Vec<_> = p.parts[..50].iter().filter(|q| q.state == FALLING).collect();
        assert_eq!(drops.len(), 1, "the drizzle spawns one a step");
        assert_eq!((drops[0].at[1] - drops[0].before[1], drops[0].movement[1]), (DRIZZLE_STREAK, 37));
        assert!(SnowMap::Map0S00.wind_heard(0) && !SnowMap::Map0S00.wind_heard(2) && !SnowMap::Map5S00.wind_heard(17));
    }
}
