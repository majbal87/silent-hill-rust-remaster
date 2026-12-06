// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The rooms' music, one rule file for every place (facts: each map's `update_music` / `room_music` in Version 1's and
//! Version 2's maps, the shared forms named in `reference/v2/native/src/maps/mod.rs:84`, the numbers read from each
//! map's file): the song on entering a place, and the layers that play each step by the room and the story.
//!
//! A place's row in `places` may name its own music (map0_s00 and map0_s01 do); every other place's comes from `of`.
//! Some places share one rule (the shared forms in the game's own code), each by name here.
//!
//! A rule picks the layers and their fade speed and hands them to the sound's `update_layers`. A place's own tables
//! (the room's layers, the layer limits) and flags are its data, kept here as the game keeps them (decision MAPOWN).
//! A few rules change a limit from a table as they go; those stay from step to step while the place is running.
//!
//! Who decided the numbers: every value is the game's own (the fade speeds, the rooms, the flags, the track numbers, the
//! layer masks, the wobble).
//!
//! The room 3 limits of the hospital's Lisa talk (`sharedData` read by a fixed place in five maps' code): only map3_s02
//! holds them there; the others read unrelated bytes. Here the same table for all five, the one the game means
//! (docs/notes/differences-from-the-original.md). Split Head's "wounded" flag is its own package's
//! (`chars::split_head_was_wounded`, read through `split_head_wounded`).

use engine::Services;

use crate::events::{set_story_flag, story_flag};
use crate::maps::clear_story_flag;
use crate::maths::{self, Vector};
use crate::sound::requests;
use crate::{GameState, World, items};

/// `x` in 4096ths, as the game writes it.
const fn q12(x: f32) -> i32 {
    (x * 4096.0) as i32
}

/// A room music rule: `room_song` is 1 on entering (the song), 0 each frame (the layers).
pub type Rule = fn(&mut World, &mut Services<'_>, u32);

/// The limits a rule has changed in a table, by the table and the limit, from step to step while the place runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoomMusic {
    pub changed: Vec<(u8, u8, u8)>,
    /// A rule's own time, and the Floatstinger's layer kept by Harry's height.
    pub time: i32,
    pub by_height: u32,
}

/// The Floatstinger's layer by height as a place is loaded (the map's file holds it): layers 2 and 4, kept alive.
const BY_HEIGHT_START: u32 = 2 | 8 | KEEP_ALIVE;

impl RoomMusic {
    /// `limits` of table `table`, each limit as a rule last changed it.
    fn limits(&self, table: u8, mut limits: [u8; 8]) -> [u8; 8] {
        for &(t, i, value) in &self.changed {
            if t == table {
                limits[i as usize] = value;
            }
        }
        limits
    }

    /// Limit `index` of table `table` changed to `value`.
    fn set(&mut self, table: u8, index: u8, value: u8) {
        match self.changed.iter_mut().find(|(t, i, _)| *t == table && *i == index) {
            Some(entry) => entry.2 = value,
            None => self.changed.push((table, index, value)),
        }
    }
}

/// The music rule of the place named `name`, if the game gives it one here (the two places with their own row, and
/// Nowhere's places, have theirs elsewhere).
pub fn of(name: &str) -> Option<Rule> {
    Some(match name {
        "map0_s02" | "map2_s01" | "map2_s04" | "map4_s01" | "map5_s02" | "map5_s03" => town_road,
        "map6_s01" => boat,
        "map1_s00" => school_fog,
        "map1_s01" => school_otherworld,
        "map1_s02" | "map1_s03" => school_upstairs,
        "map1_s05" => split_head_fight,
        "map1_s06" => school_after,
        "map2_s00" => old_town,
        "map2_s02" | "map4_s00" | "map4_s06" => shop_quarter,
        "map3_s00" | "map3_s01" | "map3_s06" => hospital_fog,
        "map3_s02" | "map3_s03" | "map3_s04" | "map3_s05" | "map4_s04" => hospital_other,
        "map4_s02" | "map4_s03" | "map4_s05" => otherworld_town,
        "map5_s00" => sewer,
        "map5_s01" => sewer_exit,
        "map6_s00" | "map6_s02" => lighthouse,
        "map6_s03" => sewer_deep,
        "map6_s04" | "map6_s05" => park,
        _ => return None,
    })
}

fn flag(w: &World, n: i32) -> bool {
    story_flag(w, n)
}

fn room(w: &World) -> i32 {
    w.save.room
}

/// The track asked for.
fn track(w: &World) -> i32 {
    w.sound.requests.song as i32
}

/// The light's flags say the flashlight may be used here.
fn dark(w: &World) -> bool {
    w.environment.current.preset.flags & crate::environment::FLASHLIGHT_ALLOWED != 0
}

/// Table `table`'s value for room `room` (a room past the table: 0).
fn at_room(table: &[u16], room: i32) -> u16 {
    usize::try_from(room).ok().and_then(|r| table.get(r)).copied().unwrap_or(0)
}

/// A value wobbling round 64 (by up to 8 from a slow sine and 32/4096 from a fast one), moved on by the step's raw time.
fn wobble(w: &mut World) -> u8 {
    let step = w.clock.delta_time_raw.wrapping_mul(0x4_0001) as u32;
    let r = &mut w.sound.requests;
    r.wobble_phase = r.wobble_phase.wrapping_add(step);
    let phase = r.wobble_phase;
    let slow = 0x4_0000u32.wrapping_add(maths::sin(&w.data, (phase >> 18) as i32).wrapping_mul(8) as u32);
    let fast = maths::sin(&w.data, ((phase & 0xFFFF) / 16) as i32).wrapping_mul(32) as u32;
    (slow.wrapping_add(fast) >> 12) as i8 as u8
}

/// One step of the layers: `layers`, `fade` (4.12 a second), `limits` (none: as the song is).
fn play(w: &mut World, s: &mut Services<'_>, layers: u32, fade: i32, limits: Option<&[u8; 8]>) {
    requests::update_layers(w, s, layers, fade, limits);
}

/// Layers: keep playing, mute all, the first alone (muting the others), the masks by name.
const KEEP_ALIVE: u32 = 1 << 8;
const MUTE_ALL: u32 = 1 << 9;
const FIRST_ALONE: u32 = 1 | MUTE_ALL;
const LAYERS_2_TO_8: u32 = 0xFE;

/// All layers at full: most of the game's limit tables.
const FULL: [u8; 8] = [128; 8];

/// The running place's layer limits, from its file (`music.limits`; none: the place's record holds none).
fn place_limits(w: &World) -> Option<[u8; 8]> {
    w.data.maps.map(&w.map.name)?.music.limits.as_slice().try_into().ok()
}

/// The running place's limit table `table`, from its file, in the file's order (none: the record holds no such table).
fn limit_table(w: &World, table: usize) -> Option<[u8; 8]> {
    w.data.maps.map(&w.map.name)?.music_limit_tables.get(table)?.limits.as_slice().try_into().ok()
}

// ---- The school ----------------------------------------------------------------------------------------------------

const SCHOOL_ROOMS: [u16; 42] =
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 2, 0, 0, 0, 0, 0, 32, 2, 2, 2, 0, 0, 0, 0, 0, 4, 0, 0, 32, 4, 4, 2, 32, 0, 0, 0, 2, 0, 0];

const GOLDEN_SUN_PLACED: i32 = 71;
const SILVER_MOON_PLACED: i32 = 72;

/// The school's courtyard rule (map1_s00, map1_s01): room 23 layer 6, or layers 2-8 kept alive once both the Golden Sun
/// and the Silver Moon are placed; elsewhere the room's layers; fading at 0.1 a second.
fn courtyard(w: &mut World, s: &mut Services<'_>) {
    let layers = if room(w) == 23 {
        if flag(w, GOLDEN_SUN_PLACED) && flag(w, SILVER_MOON_PLACED) { 0x1FE } else { 1 << 5 }
    } else {
        at_room(&SCHOOL_ROOMS, room(w)) as u32
    };
    play(w, s, layers, q12(0.1), Some(&FULL));
}

fn school_fog(w: &mut World, s: &mut Services<'_>, _room_song: u32) {
    courtyard(w, s);
}

fn school_otherworld(w: &mut World, s: &mut Services<'_>, _room_song: u32) {
    courtyard(w, s);
}

const UPSTAIRS_ROOMS: [u16; 42] =
    [0, 4, 1, 2, 4, 4, 4, 4, 4, 1, 4, 2, 2, 2, 8, 4, 2, 8, 8, 4, 0, 0, 0, 16, 4, 4, 16, 8, 16, 8, 2, 4, 2, 2, 0, 0, 4, 4, 2, 0, 2, 4];
const COURTYARD_QUESTION_MARK: i32 = 1202;
const MARK_308: i32 = 1172;
const COURTYARD_TOP_ARROWS: i32 = 1173;
const MUSIC_100: i32 = 100;
const MUSIC_107: i32 = 107;
const DOOR_SWING_HEARD: i32 = 121;
const BATHROOM_DOOR_OPEN: i32 = 96;
const PHONE_CALL_OVER: i32 = 98;
const PHONE_RINGING: i32 = 122;

/// The school's upper floors: the room's layers, fading at 0.1; the courtyard's question mark; rooms 38, 5, 11 and 7's
/// own moments.
fn school_upstairs(w: &mut World, s: &mut Services<'_>, _room_song: u32) {
    let r = room(w);
    let mut layers = at_room(&UPSTAIRS_ROOMS, r) as u32;
    let mut fade = q12(0.1);
    match r {
        23 => {
            layers = 1;
            if flag(w, COURTYARD_QUESTION_MARK) {
                layers = 0x1FE;
                if flag(w, MARK_308) || flag(w, COURTYARD_TOP_ARROWS) {
                    layers = 1 << 4;
                }
            }
        }
        38 => {
            if flag(w, MUSIC_100) && !flag(w, MUSIC_107) {
                layers = 1;
                fade = q12(0.3);
            }
        }
        5 => {
            if flag(w, DOOR_SWING_HEARD) {
                fade = q12(240.0);
                if flag(w, BATHROOM_DOOR_OPEN) {
                    layers |= 1 << 3;
                } else {
                    layers = 1;
                }
            }
        }
        11 => clear_story_flag(w, DOOR_SWING_HEARD),
        7 => {
            if !flag(w, PHONE_CALL_OVER) && flag(w, PHONE_RINGING) {
                fade = q12(240.0);
                layers = 1;
            }
        }
        _ => {}
    }
    play(w, s, layers, fade, Some(&FULL));
}

/// Whether Split Head (the first character) has been wounded: its own flag, set by its package.
fn split_head_wounded(w: &World) -> bool {
    crate::chars::split_head_was_wounded(w)
}

/// Split Head's fight: layer 1 once it is dead, layer 2 while it lives, layers 2 and 3 once it was wounded; at 0.1.
fn split_head_fight(w: &mut World, s: &mut Services<'_>, _room_song: u32) {
    let alive = w.chars.list.first().is_some_and(|c| c.health > 0);
    let layers = if !alive {
        1
    } else if split_head_wounded(w) {
        6
    } else {
        2
    };
    play(w, s, layers, q12(0.1), Some(&FULL));
}

const MOVIE_SEEN: i32 = 133;

/// The school after Split Head: layers 2-8 once the movie has played, else the first; at 0.1.
fn school_after(w: &mut World, s: &mut Services<'_>, _room_song: u32) {
    let layers = if flag(w, MOVIE_SEEN) { 0xFE } else { 1 };
    play(w, s, layers, q12(0.1), Some(&FULL));
}

// ---- The old town and the streets ----------------------------------------------------------------------------------

const BRIDGE_RUNNING: i32 = 165;
const FLAG_195: i32 = 195;

/// The old town: layer 3 where the flashlight may be used (dark), else 2; the drawbridge's room adds layer 5 while it
/// runs, the church rooms (37, 38) a layer lower, rooms 27 and 30 add layer 2, room 35 layers 2 and 3; layer 4's limit
/// wobbles while it plays; at 0.1; the limits the place's file holds.
fn old_town(w: &mut World, s: &mut Services<'_>, _room_song: u32) {
    let mut layers: u32 = if dark(w) { 4 } else { 2 };
    match room(w) {
        33 => {
            if !flag(w, FLAG_195) && flag(w, BRIDGE_RUNNING) {
                layers |= 16;
            }
        }
        37 | 38 => layers = if dark(w) { 2 } else { 1 },
        27 | 30 => layers |= 2,
        35 => layers = 2 | 4,
        _ => {}
    }
    if layers & 8 != 0 {
        let value = wobble(w);
        w.sound.requests.room_music.set(0, 3, value);
    }
    let limits = place_limits(w).map(|limits| w.sound.requests.room_music.limits(0, limits));
    play(w, s, layers, q12(0.1), limits.as_ref());
}

const SHOP_LIMITS: [u8; 8] = [128, 128, 128, 0, 128, 0, 0, 0];
const DAHLIA_MET: i32 = 295;
const FIGHT_DONE: i32 = 352;
const SHOP_KEY_TAKEN: i32 = 296;
const SHOP_OPEN: i32 = 190;

/// The antique shop's quarter (maps 2_s02, 4_s00, 4_s06): layer 2; room 17 adds layer 3 from meeting Dahlia until after
/// the Floatstinger, room 12 adds layer 5 before meeting her; layer 4 while the shop's key is taken and the shop not yet
/// open, its limit wobbling; at 0.1.
fn shop_quarter(w: &mut World, s: &mut Services<'_>, _room_song: u32) {
    let mut layers: u32 = 2;
    match room(w) {
        17 => {
            if flag(w, DAHLIA_MET) && !flag(w, FIGHT_DONE) {
                layers = 2 | 4;
            }
        }
        12 => {
            if !flag(w, DAHLIA_MET) {
                layers = 2 | 16;
            }
        }
        _ => {}
    }
    if flag(w, SHOP_KEY_TAKEN) && !flag(w, SHOP_OPEN) {
        layers |= 8;
    }
    if layers & 8 != 0 {
        let value = wobble(w);
        w.sound.requests.room_music.set(0, 3, value);
    }
    let limits = w.sound.requests.room_music.limits(0, SHOP_LIMITS);
    play(w, s, layers, q12(0.1), Some(&limits));
}

// ---- The roads, the bar and the boat ----------------------------------------------------------------------------------

const FLAG_182: i32 = 182;
const VISION_BEGUN: i32 = 312;
const CYBIL_TALK_OVER: i32 = 303;
const CYBIL_MET: i32 = 311;
const CREATURE_FIGHTING: i32 = 381;
const BAR_FIGHT_OVER: i32 = 379;
const FLAG_378: i32 = 378;
const VIAL_TAKEN: i32 = 391;
const KAUFMANN_HERE: i32 = 395;
const FLAG_423: i32 = 423;
const FLAG_424: i32 = 424;
const FLAG_425: i32 = 425;
const FLAG_426: i32 = 426;
const FLAG_427: i32 = 427;
const TRACK_7: i32 = 7;
const TRACK_6: i32 = 6;
const TRACK_20: i32 = 20;
const TRACK_23: i32 = 23;
const TRACK_29: i32 = 29;
const KAUFMANN_SONG: i32 = 34;

/// The song on entering a road's room: room 5 track 6; room 18 track 29 before the bar's fight is over, then track 7;
/// room 17 track 7; other rooms keep the song.
fn road_song(w: &mut World) {
    let song = match room(w) {
        5 => TRACK_6,
        18 => {
            if flag(w, BAR_FIGHT_OVER) { TRACK_7 } else { TRACK_29 }
        }
        17 => TRACK_7,
        _ => return,
    };
    requests::change_song(w, song);
}

/// The roads' layers by room, each group with its own limit table of the nine the place's file holds (the same rule in
/// all seven places, each reading its own file's tables): at 0.1 with the first table unless a room says otherwise.
fn road_layers(w: &mut World, s: &mut Services<'_>) {
    let mut fade = q12(0.1);
    let mut limits = 0;
    let layers = match room(w) {
        1 => {
            fade = q12(240.0);
            if flag(w, FLAG_182) { LAYERS_2_TO_8 } else { FIRST_ALONE }
        }
        2..=4 => {
            limits = 1;
            if dark(w) { 2 } else { 1 }
        }
        10 | 12 | 13 => {
            fade = q12(0.25);
            limits = 2;
            if flag(w, VISION_BEGUN) {
                4 | 8
            } else if !flag(w, CYBIL_TALK_OVER) {
                if flag(w, CYBIL_MET) {
                    fade = q12(0.125);
                    2
                } else {
                    fade = q12(240.0);
                    FIRST_ALONE
                }
            } else {
                8
            }
        }
        11 => FIRST_ALONE,
        17 => {
            limits = 3;
            FIRST_ALONE
        }
        18 => {
            limits = if track(w) == TRACK_7 { 4 } else { 5 };
            if flag(w, BAR_FIGHT_OVER) {
                if flag(w, CREATURE_FIGHTING) {
                    fade = q12(240.0);
                    clear_story_flag(w, CREATURE_FIGHTING);
                } else {
                    fade = q12(0.125);
                }
                FIRST_ALONE | KEEP_ALIVE
            } else if flag(w, CREATURE_FIGHTING) {
                fade = q12(240.0);
                LAYERS_2_TO_8 | KEEP_ALIVE
            } else {
                fade = if flag(w, FLAG_378) { q12(0.25) } else { q12(0.125) };
                FIRST_ALONE | KEEP_ALIVE
            }
        }
        6..=9 => {
            if track(w) == KAUFMANN_SONG {
                if flag(w, VIAL_TAKEN) {
                    fade = q12(240.0);
                    FIRST_ALONE
                } else if flag(w, KAUFMANN_HERE) {
                    fade = q12(240.0);
                    LAYERS_2_TO_8
                } else {
                    FIRST_ALONE
                }
            } else {
                limits = 6;
                1
            }
        }
        5 => 1,
        19 | 20 => {
            if track(w) == TRACK_23 {
                limits = 7;
                fade = q12(0.25);
                if flag(w, FLAG_423) && !flag(w, FLAG_424) {
                    if flag(w, FLAG_427) { 2 | 8 | 16 } else { 2 | 4 | 8 }
                } else if flag(w, FLAG_425) && !flag(w, FLAG_426) {
                    2 | 4
                } else {
                    2
                }
            } else {
                limits = 8;
                2 | 4 | 16
            }
        }
        _ => LAYERS_2_TO_8,
    };
    let limits = limit_table(w, limits);
    play(w, s, layers, fade, limits.as_ref());
}

fn town_road(w: &mut World, s: &mut Services<'_>, room_song: u32) {
    if room_song != 0 {
        road_song(w);
    } else {
        road_layers(w, s);
    }
}

/// The boat (map6_s01): the song on entering, track 23 before the meeting is over or between flags 425 and 426, else
/// track 20; the roads' layers each frame.
fn boat(w: &mut World, s: &mut Services<'_>, room_song: u32) {
    if room_song != 0 {
        let track = if !flag(w, FLAG_424) || (flag(w, FLAG_425) && !flag(w, FLAG_426)) { TRACK_23 } else { TRACK_20 };
        requests::change_song(w, track);
    } else {
        road_layers(w, s);
    }
}

// ---- The hospital ----------------------------------------------------------------------------------------------------

const HOSPITAL_FOG_ROOMS: [u16; 32] = [0, 4, 4, 20, 4, 4, 0, 0, 4, 4, 20, 28, 4, 4, 4, 4, 36, 36, 0, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const KAUFMANN_MET: i32 = 197;
const GENERATOR_ON: i32 = 211;
const PREP_ROOM_ARROW_MARK: i32 = 1552;
const CORRIDOR_ARROWS_MARK: i32 = 1558;
const STAIRS_LOCKED_MARK: i32 = 1427;
const TRACK_16: i32 = 16;
const TRACK_25: i32 = 25;
const TRACK_34: i32 = 34;
/// Beyond this z in room 1 (the hospital's entrance), layers 2 and 3 before Kaufmann is met: 143.2 metres.
const ENTRANCE_Z: i32 = 0x8_F333;

/// The hospital in the fog (maps 3_s00, 3_s01, 3_s06): the song on entering, track 16 once Dahlia is met, else 25;
/// each frame the layers by the track (no limits), at 0.15 unless a case says otherwise.
fn hospital_fog(w: &mut World, s: &mut Services<'_>, room_song: u32) {
    if room_song != 0 {
        requests::change_song(w, if flag(w, DAHLIA_MET) { TRACK_16 } else { TRACK_25 });
        return;
    }
    let mut fade = q12(0.15);
    let layers: u32 = match track(w) {
        TRACK_16 => {
            let r = room(w);
            let mut layers = at_room(&HOSPITAL_FOG_ROOMS, r) as u32;
            match r {
                1 => {
                    if !flag(w, KAUFMANN_MET) {
                        layers = if w.harry.position[2] > ENTRANCE_Z { 0x6 } else { 0xE };
                    }
                }
                17 | 20 => {
                    if flag(w, GENERATOR_ON) {
                        layers |= 0x40;
                    }
                }
                _ => {}
            }
            if flag(w, PREP_ROOM_ARROW_MARK) && flag(w, CORRIDOR_ARROWS_MARK) {
                layers |= 0x11E;
            }
            layers
        }
        TRACK_34 => {
            if !flag(w, STAIRS_LOCKED_MARK) {
                fade = q12(240.0);
                0x201
            } else if flag(w, KAUFMANN_MET) {
                fade = q12(0.2);
                0x201
            } else {
                fade = q12(240.0);
                0x1FE
            }
        }
        TRACK_25 => {
            if !flag(w, DAHLIA_MET) {
                fade = q12(240.0);
                0x1FE
            } else {
                fade = q12(0.2);
                0x301
            }
        }
        _ => 1,
    };
    play(w, s, layers, fade, None);
}

const HOSPITAL_ROOMS: [u16; 62] = [
    0, 0, 0, 0, 14, 2, 8, 8, 0, 0, 8, 6, 4, 1, 4, 4, 0, 0, 0, 0, 0, 2, 2, 4, 10, 2, 4, 2, 2, 10, 2, 4, 24, 40, 48, 4, 4, 4, 2,
    2, 2, 2, 2, 6, 16, 4, 16, 8, 2, 10, 14, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];
const HOSPITAL_LIMITS: [u8; 8] = [128, 128, 128, 128, 128, 96, 96, 0];
const LISA_TALK_LIMITS: [u8; 8] = [128, 112, 128, 128, 0, 0, 0, 0];
const FIRST_SCENE_OVER: i32 = 338;
const SECOND_SCENE_OVER: i32 = 340;
const BETWEEN_SCENES_DONE: i32 = 339;
const MUSIC_STATE_285: i32 = 285;
const MUSIC_STATE_286: i32 = 286;
const LISA_TALK_BEGUN: i32 = 293;
const LISA_TALK_OVER: i32 = 294;
const BASEMENT_ASKED: i32 = 298;
const LAST_LINE: i32 = 299;
const ALESSA_SEEN_HOSPITAL: i32 = 260;
const FLAG_237: i32 = 237;
const TRACK_2: i32 = 2;
const TRACK_8: i32 = 8;
const TRACK_31: i32 = 31;
const TRACK_32: i32 = 32;
const EXAMINATION_ROOM_KEY: u8 = 75;

/// The hospital (maps 3_s02, 3_s03, 3_s04, 3_s05, 4_s04): the song on entering, track 2 after flag 237, else track 8;
/// each frame the layers by the track and the room, at 0.15 unless a case says otherwise, with the map's limits.
fn hospital_other(w: &mut World, s: &mut Services<'_>, room_song: u32) {
    if room_song != 0 {
        requests::change_song(w, if flag(w, FLAG_237) { TRACK_2 } else { TRACK_8 });
        return;
    }
    let mut limits = HOSPITAL_LIMITS;
    let mut fade = q12(0.15);
    let track = track(w);
    let r = room(w);
    let layers: u32 = if track == TRACK_8 {
        fade = q12(240.0);
        LAYERS_2_TO_8
    } else if track == TRACK_32 {
        if flag(w, FIRST_SCENE_OVER) {
            if flag(w, SECOND_SCENE_OVER) {
                4
            } else if flag(w, BETWEEN_SCENES_DONE) {
                0xE
            } else {
                2
            }
        } else {
            1
        }
    } else {
        let mut layers = at_room(&HOSPITAL_ROOMS, r) as u32;
        match r {
            23 | 26 | 38 | 45 => {
                if !(flag(w, MUSIC_STATE_285) || flag(w, MUSIC_STATE_286)) {
                    layers = 0x1E;
                } else if flag(w, MUSIC_STATE_285) {
                    set_story_flag(w, MUSIC_STATE_286);
                }
            }
            5 | 25 | 37 => {
                if !flag(w, MUSIC_STATE_285) && flag(w, MUSIC_STATE_286) {
                    set_story_flag(w, MUSIC_STATE_285);
                    clear_story_flag(w, MUSIC_STATE_286);
                }
                if !flag(w, MUSIC_STATE_285) {
                    layers = 0x1FE;
                } else if !flag(w, MUSIC_STATE_286) {
                    layers = 0x13E;
                }
            }
            4 | 6 | 7 | 10..=15 | 21 | 22 | 24 | 27..=32 | 34..=36 | 39..=44 | 46 | 47 => {
                if r == 4 && !items::inventory::remove(w, EXAMINATION_ROOM_KEY, 0) {
                    layers = 1;
                }
                set_story_flag(w, MUSIC_STATE_286);
            }
            3 => {
                if track == TRACK_31 {
                    limits = LISA_TALK_LIMITS;
                    if !flag(w, LISA_TALK_BEGUN) {
                        fade = q12(240.0);
                        layers = 4;
                    } else if !flag(w, BASEMENT_ASKED) {
                        fade = q12(0.25);
                        layers = 2;
                    } else if !flag(w, LAST_LINE) {
                        fade = q12(0.125);
                        layers = 8;
                    } else if !flag(w, LISA_TALK_OVER) {
                        fade = q12(0.5);
                        layers = FIRST_ALONE;
                    } else {
                        fade = q12(240.0);
                        layers = 1;
                    }
                } else {
                    layers = FIRST_ALONE;
                }
            }
            58 => {
                if !flag(w, ALESSA_SEEN_HOSPITAL) {
                    layers = 1;
                }
            }
            _ => {}
        }
        layers
    };
    play(w, s, layers, fade, Some(&limits));
}

// ---- The other world's town -------------------------------------------------------------------------------------------

const OTHER_TOWN_ROOMS: [u16; 22] = [0, 48, 40, 40, 60, 36, 56, 52, 0, 44, 0, 44, 52, 32, 32, 6, 0, 2, 0, 0, 0, 0];
const OTHER_TOWN_LIMITS: [u8; 8] = [128, 128, 96, 80, 80, 112, 0, 0];
const FIRST_KEPT: u32 = 1 | KEEP_ALIVE;
const FLOATSTINGER_COME: i32 = 348;
const FLOATSTINGER_FIGHT_OVER: i32 = 350;
const AFTER_FLOATSTINGER: i32 = 352;
const ROOM_19_ENTERED: i32 = 334;
const SCREENS_ON: i32 = 333;
const SCREENS_SEEN: i32 = 330;
const FENCE_GIVES_WAY: i32 = 320;
const TWINFEELER_GONE: i32 = 327;
const FIGHT_STARTED: i32 = 324;
const TWINFEELER_RISING: i32 = 329;
const MUSIC_FLAG_314: i32 = 314;
const TRACK_13: i32 = 13;
const TRACK_33: i32 = 33;

/// The other world's town (maps 4_s02, 4_s03, 4_s05), by the track playing; see the game's own comment for each case.
fn otherworld_town(w: &mut World, s: &mut Services<'_>, _room_song: u32) {
    let mut fade = q12(0.1);
    let r = room(w);
    let track = track(w);
    let (health, y) = (w.chars.list.first().map_or(0, |c| c.health), w.chars.list.first().map_or(0, |c| c.position[1]));
    let (layers, limits): (u32, [u8; 8]) = if track == TRACK_13 {
        let layers = match r {
            15 => 4,
            16 => 2 | 4,
            14 => {
                if flag(w, AFTER_FLOATSTINGER) {
                    fade = q12(10.0);
                    FIRST_KEPT
                } else if flag(w, FLOATSTINGER_FIGHT_OVER) {
                    fade = q12(0.125);
                    FIRST_KEPT
                } else if flag(w, FLOATSTINGER_COME) {
                    if health < q12(1000.0) {
                        0x1FE
                    } else {
                        let height = w.harry.position[1];
                        let music = &mut w.sound.requests.room_music;
                        if music.by_height == 0 {
                            music.by_height = BY_HEIGHT_START;
                        }
                        if height > q12(-0.5) {
                            music.by_height = 2 | 8 | KEEP_ALIVE;
                        } else if height < q12(-2.5) {
                            music.by_height = 2 | 16 | KEEP_ALIVE;
                        }
                        let mut layers = music.by_height;
                        if health < q12(2000.0) {
                            layers |= 4 | 32;
                        } else if health < q12(3000.0) {
                            layers |= 4;
                        }
                        layers
                    }
                } else {
                    fade = q12(1.0);
                    FIRST_KEPT
                }
            }
            _ => 1,
        };
        (layers, FULL)
    } else if track == TRACK_33 {
        let layers = match r {
            18 => {
                if flag(w, ROOM_19_ENTERED) || !flag(w, SCREENS_ON) {
                    2
                } else if flag(w, SCREENS_SEEN) {
                    fade = q12(40.0);
                    2 | 4 | 8 | 16
                } else {
                    2 | 4 | 8
                }
            }
            19 => {
                set_story_flag(w, ROOM_19_ENTERED);
                if flag(w, FENCE_GIVES_WAY) { FIRST_KEPT } else { 4 | KEEP_ALIVE }
            }
            21 => 8,
            20 => {
                if flag(w, TWINFEELER_GONE) {
                    16 | KEEP_ALIVE
                } else if flag(w, FIGHT_STARTED) || flag(w, TWINFEELER_RISING) {
                    fade = q12(0.5);
                    if health > 0 && y < q12(1.0) { 32 | 64 | KEEP_ALIVE } else { 32 | KEEP_ALIVE }
                } else {
                    16 | KEEP_ALIVE
                }
            }
            _ => FIRST_KEPT,
        };
        (layers, FULL)
    } else {
        let layers = if !flag(w, MUSIC_FLAG_314) {
            if w.harry.position[2] < q12(40.0) {
                set_story_flag(w, MUSIC_FLAG_314);
            }
            2
        } else {
            at_room(&OTHER_TOWN_ROOMS, r) as u32
        };
        (layers, OTHER_TOWN_LIMITS)
    };
    play(w, s, layers, fade, Some(&limits));
}

// ---- The sewers -------------------------------------------------------------------------------------------------------

const SEWER_ROOMS: [u16; 15] = [0, 6, 2, 12, 6, 36, 6, 12, 32, 2, 6, 8, 20, 12, 36];
const SEWER_LIMITS: [u8; 8] = [128, 128, 255, 128, 128, 128, 0, 0];
const EXIT_KEY_TAKEN: i32 = 354;

/// The sewers: the room's layers, with layers 2, 4 and 6 once the exit key is taken; at 0.25.
fn sewer(w: &mut World, s: &mut Services<'_>, _room_song: u32) {
    let mut layers = at_room(&SEWER_ROOMS, room(w)) as u32;
    if flag(w, EXIT_KEY_TAKEN) {
        layers |= 2 | 8 | 32;
    }
    play(w, s, layers, q12(0.25), Some(&SEWER_LIMITS));
}

const SEWER_EXIT_ROOMS: [u16; 12] = [0, 22, 22, 26, 26, 30, 30, 30, 30, 18, 18, 18];
const SEWER_EXIT_LIMITS: [u8; 8] = [128, 128, 128, 128, 128, 0, 0, 0];

/// The sewers' way out: the room's layers, layer 4 as loud as Harry is far into the area (see the game's own comment),
/// times a slow pulse; at 0.2.
fn sewer_exit(w: &mut World, s: &mut Services<'_>, _room_song: u32) {
    let (x, z) = (w.harry.position[0], w.harry.position[2]);
    let r = room(w);
    let layers = at_room(&SEWER_EXIT_ROOMS, r) as u32;
    let inside = if r == 10 {
        (x.wrapping_add(q12(150.0))).min(q12(-25.0).wrapping_sub(z)) / 2
    } else if z > q12(-120.0) {
        x.wrapping_sub(q12(16.0)).min(q12(-48.0).wrapping_sub(z))
    } else {
        let far_x = if x > 0 { x.wrapping_sub(q12(16.0)) } else { q12(-52.0).wrapping_sub(x) };
        far_x.max(q12(-144.0).wrapping_sub(z))
    };
    let dt = w.clock.delta_time;
    let music = &mut w.sound.requests.room_music;
    music.time = music.time.wrapping_add(dt);
    let time = music.time;
    let inside = inside.clamp(0, q12(32.0) - 1);
    let pulse = (maths::sin(&w.data, time / 12) + q12(2.0)) / 2;
    let value = (((inside as i64 * pulse as i64) >> 12) as i32 / q12(0.5)) as u8;
    w.sound.requests.room_music.set(0, 4, value);
    let limits = w.sound.requests.room_music.limits(0, SEWER_EXIT_LIMITS);
    play(w, s, layers, q12(0.2), Some(&limits));
}

const DEEP_ROOMS: [u16; 21] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 14, 22, 510, 510, 510, 510];
const DEEP_LIMITS: [u8; 8] = [128, 128, 255, 96, 96, 80, 80, 80];
const LOUDEST_AT: Vector = [94208, 0, 81920];
const FLOOR_FELL: i32 = 435;
const CLIMBED_DOWN: i32 = 431;
const CLIMBING_OUT: i32 = 437;

/// A layer's limit for a distance `left` to go, `per_metre` less per metre left (full once passed).
fn limit_by(left: i32, per_metre: i32) -> u8 {
    if left < 0 {
        return 80;
    }
    (80 - (((left as i64) * per_metre as i64) >> 12) as i32).max(0) as u8
}

/// The deep sewer: before the floor fell, layers 2 and 3 once Harry climbed down, else layer 2 fading faster; after, the
/// room's layers (the sixth louder near (23, 20) in room 17; the seventh and eighth toward x 64 and 80 beyond), or only
/// the first once he started climbing out.
fn sewer_deep(w: &mut World, s: &mut Services<'_>, _room_song: u32) {
    let r = room(w);
    let mut fade = 0x400;
    let layers: u32;
    if flag(w, FLOOR_FELL) {
        if flag(w, CLIMBING_OUT) {
            layers = 1;
            fade = 0x547;
        } else {
            layers = at_room(&DEEP_ROOMS, r) as u32;
            let x = w.harry.position[0];
            match r {
                15 | 16 => {
                    let m = &mut w.sound.requests.room_music;
                    m.set(0, 5, 0);
                    m.set(0, 6, 0);
                    m.set(0, 7, 0);
                }
                17 => {
                    let distance = maths::distance_xz(w.harry.position, LOUDEST_AT);
                    let limit = if distance < q12(5.0) { 80 } else { limit_by(distance.wrapping_sub(q12(5.0)), 3) };
                    let m = &mut w.sound.requests.room_music;
                    m.set(0, 5, limit);
                    m.set(0, 6, 0);
                    m.set(0, 7, 0);
                }
                18..=20 => {
                    let m = &mut w.sound.requests.room_music;
                    m.set(0, 5, 80);
                    m.set(0, 6, limit_by(q12(64.0).wrapping_sub(x), 3));
                    m.set(0, 7, limit_by(q12(80.0).wrapping_sub(x), 5));
                }
                _ => {}
            }
        }
    } else if flag(w, CLIMBED_DOWN) {
        layers = 2 | 4;
    } else {
        layers = 2;
        fade = 0x547;
    }
    let limits = w.sound.requests.room_music.limits(0, DEEP_LIMITS);
    play(w, s, layers, fade, Some(&limits));
}

// ---- The lighthouse -------------------------------------------------------------------------------------------------------

const LIGHTHOUSE_ROOMS_1: [u16; 21] = [0, 0, 0, 38, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 70, 14, 22, 22, 14, 14, 0];
const LIGHTHOUSE_ROOMS_2: [u16; 21] = [0, 0, 0, 38, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 70, 14, 22, 30, 62, 126, 0];
const LIGHTHOUSE_LIMITS: [u8; 8] = [128, 128, 128, 128, 128, 48, 40, 56];
const ALESSA_SEEN: i32 = 410;
const FLAG_402: i32 = 402;
const STONE_EVERYWHERE: i32 = 469;
const STONE_USED_HERE: i32 = 460;
const STONE_SCENE: i32 = 417;
const BEAMED_UP: i32 = 418;
const UFO_LEAVING: i32 = 419;
const TRACK_5: i32 = 5;
const TRACK_21: i32 = 21;
const TRACK_41: i32 = 41;
const MUSIC_DUCK: u32 = 8;
const FADE_IN_START: i32 = 6;
const FADE_OUT_START: i32 = 2;

/// The lighthouse (maps 6_s00, 6_s02), at 0.2 with its limits unless a case says otherwise, then the third layer's limit
/// a slow wave.
fn lighthouse(w: &mut World, s: &mut Services<'_>, _room_song: u32) {
    let r = room(w);
    let mut fade = q12(0.2);
    let mut use_limits = true;
    let layers: u32 = match track(w) {
        TRACK_5 => {
            w.sound.requests.music_flags &= !MUSIC_DUCK;
            let state = w.states.game_state;
            let at_once = match state {
                GameState::InventoryScreen | GameState::LoadStatusScreen => {
                    (state != GameState::InventoryScreen || w.states.steps[1] != 25) && w.states.previous != GameState::SaveScreen
                }
                GameState::SaveScreen => {
                    let status = w.fade.status;
                    status >= FADE_IN_START || status < FADE_OUT_START
                }
                _ => false,
            };
            if at_once {
                fade = q12(240.0);
                0xFE
            } else {
                fade = q12(3.0);
                0x201
            }
        }
        TRACK_41 => {
            use_limits = false;
            if flag(w, UFO_LEAVING) {
                fade = q12(2.0);
                0x104
            } else if !flag(w, BEAMED_UP) {
                fade = q12(2.0);
                0x102
            } else {
                0x301
            }
        }
        TRACK_21 => {
            if flag(w, STONE_EVERYWHERE) {
                0x301
            } else if flag(w, STONE_SCENE) && !flag(w, STONE_USED_HERE) {
                0x101
            } else {
                0x1FE
            }
        }
        _ => {
            if flag(w, ALESSA_SEEN) {
                let layers = at_room(&LIGHTHOUSE_ROOMS_1, r) as u32;
                if flag(w, FLAG_426) { layers | 0x80 } else { layers }
            } else if flag(w, FLAG_402) {
                at_room(&LIGHTHOUSE_ROOMS_2, r) as u32
            } else {
                6
            }
        }
    };
    let loudest = if (15..20).contains(&r) { 127 } else { 96 };
    let dt = w.clock.delta_time;
    let music = &mut w.sound.requests.room_music;
    music.time = music.time.wrapping_add(dt);
    let time = music.time;
    let wave = (maths::sin(&w.data, time / 12) + q12(3.0)) / 4;
    w.sound.requests.room_music.set(0, 2, (loudest * wave >> 12) as u8);
    if use_limits {
        let limits = w.sound.requests.room_music.limits(0, LIGHTHOUSE_LIMITS);
        play(w, s, layers, fade, Some(&limits));
    } else {
        play(w, s, layers, fade, None);
    }
}

// ---- The amusement park ---------------------------------------------------------------------------------------------------

const PARK_LIMITS: [u8; 8] = [128, 128, 0, 0, 128, 128, 0, 0];
const PARK_LIMITS_2: [u8; 8] = [128, 128, 128, 128, 128, 0, 0, 0];
const PARK_LIMITS_3: [u8; 8] = [128, 128, 128, 0, 0, 0, 0, 0];
const PARK_POINT: Vector = [-65536, 0, -262144];
const FLAG_440: i32 = 440;
const FLAG_443: i32 = 443;
const FLAG_444: i32 = 444;
const FLAG_445: i32 = 445;
const FLAG_446: i32 = 446;
const FLAG_447: i32 = 447;
const FLAG_448: i32 = 448;
const FLAG_455: i32 = 455;
const FLAG_461: i32 = 461;
const FLAG_462: i32 = 462;
const FLAG_463: i32 = 463;
const FLAG_464: i32 = 464;
const FLAG_465: i32 = 465;
const FLAG_470: i32 = 470;
const TRACK_36: i32 = 36;
const TRACK_37: i32 = 37;
const TRACK_39: i32 = 39;

/// The amusement park (maps 6_s04, 6_s05): on entering the map's song; each frame the layers by the track, at 0.2 unless
/// a case says otherwise; see the game's own comment for each case.
fn park(w: &mut World, s: &mut Services<'_>, room_song: u32) {
    if room_song == 1 {
        requests::change_song(w, if flag(w, FLAG_440) { TRACK_39 } else { TRACK_37 });
        return;
    }
    let mut fade = q12(0.2);
    let (layers, limits): (u32, [u8; 8]) = match track(w) {
        TRACK_36 => {
            fade = q12(0.1);
            let layers = if flag(w, FLAG_465) {
                0x20
            } else if !flag(w, FLAG_464) {
                fade = q12(240.0);
                2
            } else {
                0x10
            };
            (layers, PARK_LIMITS)
        }
        TRACK_39 => {
            let mut second: Option<u8> = None;
            let layers = KEEP_ALIVE
                | if flag(w, FLAG_445) {
                    if flag(w, FLAG_448) {
                        if flag(w, FLAG_462) { 0x10 } else { 0 }
                    } else if flag(w, FLAG_470) {
                        second = Some(0x80);
                        fade = q12(0.5);
                        if !flag(w, FLAG_447) {
                            if flag(w, FLAG_463) { 1 } else { 2 }
                        } else {
                            fade = q12(240.0);
                            1
                        }
                    } else if flag(w, FLAG_446) {
                        second = Some(0);
                        fade = q12(240.0);
                        1
                    } else {
                        second = Some(0x60);
                        0xA
                    }
                } else {
                    second = Some(0x60);
                    if flag(w, FLAG_443) {
                        if flag(w, FLAG_444) || flag(w, FLAG_455) { 0xA } else { 8 }
                    } else {
                        fade = q12(240.0);
                        if flag(w, FLAG_461) { 4 } else { MUTE_ALL | 1 }
                    }
                };
            if let Some(value) = second {
                w.sound.requests.room_music.set(1, 1, value);
            }
            (layers, w.sound.requests.room_music.limits(1, PARK_LIMITS_2))
        }
        _ => {
            let mut limit = 0;
            let layers = match room(w) {
                3 => {
                    let distance = maths::distance_xz(w.harry.position, PARK_POINT);
                    limit = if distance < q12(10.0) {
                        q12(0.03125)
                    } else {
                        let falling = ((distance.wrapping_sub(q12(10.0)) as i64 * q12(0.004) as i64) >> 12) as i32;
                        q12(0.03125).wrapping_sub(falling).max(0)
                    };
                    4
                }
                1 | 2 | 4 | 5 => 2,
                _ => 1,
            };
            w.sound.requests.room_music.set(2, 2, limit as u8);
            (layers, w.sound.requests.room_music.limits(2, PARK_LIMITS_3))
        }
    };
    play(w, s, layers, fade, Some(&limits));
}

// ---- Nowhere ----------------------------------------------------------------------------------------------------------

/// The place's limit tables by song, in its file's order: the Lisa song's, the first rooms', the rooms', the two after
/// the last fight's.
const NOWHERE_LISA: usize = 0;
const NOWHERE_FIRST_ROOMS: usize = 1;
const NOWHERE_ROOMS: usize = 2;
const NOWHERE_SONG_29: usize = 3;
const NOWHERE_SONG_40: usize = 4;

const AT_ONCE: i32 = q12(240.0);
const MUSIC_RADIO: u32 = 4;
const LAYER_2: u32 = 1 << 1;
const LAYER_3: u32 = 1 << 2;
const LAYER_4: u32 = 1 << 3;
const LAYER_5: u32 = 1 << 4;
const LAYER_6: u32 = 1 << 5;
const LAYER_7: u32 = 1 << 6;
const LAYER_8: u32 = 1 << 7;

/// The fight's flag on the third character that song 40's layers follow.
const CHARACTER_FLAG_4: i16 = 4;

/// The layers of the running place's room table (`music_room_layers`, the first) for room `room`.
fn nowhere_room_layers(w: &World, room: i32) -> u32 {
    let table = w.data.maps.map(&w.map.name).and_then(|m| m.music_room_layers.first());
    table.map_or(0, |t| at_room(&t.layers, room)) as u32
}

/// Story flag 572 set once the song's layers aren't set up.
fn set_572_once_quiet(w: &mut World) {
    if w.sound.requests.song_layers == 0 {
        set_story_flag(w, 572);
    }
}

/// Nowhere (maps 7_s00 to 7_s03), each frame: the song playing and the room pick which of the song's layers sound and
/// how fast they fade (0.1 a second unless a case says otherwise), by the story's flags; each song with its own limits
/// from the place's file. The last fight's songs (35, 29, 40) follow the fight.
pub fn nowhere(w: &mut World, s: &mut Services<'_>) {
    let mut layers: u32 = 1;
    let mut fade = q12(0.1);
    let r = room(w);
    let mut limits: Option<usize> = None;
    let song = track(w);
    match song {
        TRACK_5 => {
            w.sound.requests.music_flags &= !MUSIC_DUCK;
            (layers, fade) = nowhere_menu(w);
        }
        4 => {
            limits = Some(NOWHERE_LISA);
            layers = match r {
                20 | 21 | 23 | 24 => {
                    if flag(w, 482) || flag(w, 483) {
                        fade = AT_ONCE;
                        LAYER_3
                    } else if flag(w, 571) {
                        if flag(w, 572) {
                            fade = q12(5.0);
                            LAYER_3
                        } else {
                            fade = AT_ONCE;
                            set_572_once_quiet(w);
                            FIRST_ALONE
                        }
                    } else if flag(w, 572) {
                        fade = q12(1.0);
                        FIRST_ALONE
                    } else if flag(w, 570) {
                        fade = q12(1.0);
                        set_572_once_quiet(w);
                        FIRST_ALONE
                    } else {
                        LAYER_2
                    }
                }
                _ => FIRST_ALONE,
            };
        }
        10 | 15 => {
            limits = Some(NOWHERE_FIRST_ROOMS);
            match r {
                1 => {
                    if !flag(w, 476) {
                        layers = 1;
                    } else if flag(w, 471) {
                        fade = AT_ONCE;
                        layers = FIRST_ALONE;
                    } else if flag(w, 474) {
                        layers = 1;
                    } else {
                        fade = AT_ONCE;
                        layers = LAYERS_2_TO_8;
                    }
                }
                2 => {
                    if flag(w, 475) {
                        fade = q12(1.0);
                        layers = LAYERS_2_TO_8;
                    } else {
                        fade = q12(0.25);
                        layers = FIRST_ALONE;
                    }
                }
                3 => {
                    fade = q12(0.15);
                    layers = FIRST_ALONE;
                }
                _ => layers = 1,
            }
        }
        14 | 22 => {
            limits = Some(NOWHERE_ROOMS);
            layers = nowhere_room_layers(w, r);
            match r {
                36 => fade = q12(0.5),
                21 => fade = AT_ONCE,
                4 => {
                    if !flag(w, 485) {
                        layers = 1;
                    }
                }
                7 => {
                    // The Key of Phaleg taken.
                    if !flag(w, 527) {
                        layers = 1;
                    }
                }
                22 => {
                    if flag(w, 487) && !flag(w, 489) {
                        layers = LAYER_3 | LAYER_4;
                    }
                }
                17 => {
                    if flag(w, 486) {
                        layers = if !flag(w, 549) { LAYER_5 } else { LAYER_3 };
                    }
                }
                25 => {
                    if !flag(w, 492) && flag(w, 498) {
                        layers |= LAYER_3;
                    }
                    if !flag(w, 494) && flag(w, 499) {
                        layers |= LAYER_2;
                    }
                }
                29 => {
                    let second = song == 22;
                    layers = if flag(w, 555) {
                        if second { LAYER_3 } else { LAYER_4 }
                    } else if flag(w, 573) {
                        if flag(w, 552) {
                            if second { LAYER_4 } else { LAYER_2 }
                        } else if second {
                            LAYER_4 | LAYER_5
                        } else {
                            LAYER_2 | LAYER_5
                        }
                    } else if !flag(w, 557) {
                        // The Dagger of Melchior taken.
                        if flag(w, 538) { LAYER_3 | LAYER_4 } else { LAYER_3 }
                    } else {
                        LAYER_5
                    };
                }
                31 => {
                    if !flag(w, 548) {
                        layers = 1;
                    }
                }
                32 => {
                    if !flag(w, 551) {
                        fade = AT_ONCE;
                        layers = 1;
                    }
                }
                33 => {
                    if !flag(w, 560) {
                        layers = 0;
                        for f in 540..545 {
                            if flag(w, f) {
                                layers = layers.wrapping_mul(2) | LAYER_2;
                            }
                        }
                    }
                }
                _ => {}
            }
            // Song 22 swaps layers 2 and 3.
            if song == 22 {
                let (second, third) = (layers & LAYER_2, layers & LAYER_3);
                layers ^= second | third;
                layers |= second.wrapping_mul(2) | third >> 1;
            }
        }
        35 => (layers, fade) = nowhere_fight(w, fade),
        29 => {
            limits = Some(NOWHERE_SONG_29);
            fade = AT_ONCE;
            if !flag(w, 576) {
                layers = 1 | KEEP_ALIVE;
            } else {
                if flag(w, 591) {
                    w.sound.requests.music_flags |= MUSIC_RADIO;
                }
                layers = KEEP_ALIVE;
            }
        }
        40 => {
            limits = Some(NOWHERE_SONG_40);
            (layers, fade) = nowhere_last_song(w, s, fade);
        }
        _ => {}
    }
    let limits = limits.and_then(|table| limit_table(w, table));
    play(w, s, layers, fade, limits.as_ref());
}

/// Song 5 (the menus' and save screens'): the first layer back at 3 a second once a save screen fades or is left, else
/// layers 2-8 at once.
fn nowhere_menu(w: &World) -> (u32, i32) {
    let state = w.states.game_state;
    let back = (FIRST_ALONE, q12(3.0));
    let away = (LAYERS_2_TO_8, AT_ONCE);
    match state {
        GameState::InventoryScreen | GameState::LoadStatusScreen => {
            if (state != GameState::InventoryScreen || w.states.steps[1] != 25) && w.states.previous != GameState::SaveScreen {
                away
            } else {
                back
            }
        }
        GameState::SaveScreen => {
            if (FADE_OUT_START..FADE_IN_START).contains(&w.fade.status) { back } else { away }
        }
        _ => back,
    }
}

/// Song 35 (the last fight): by the fight's flags and the boss's health (the first character's, under 500).
fn nowhere_fight(w: &World, fade: i32) -> (u32, i32) {
    if flag(w, 582) {
        return (FIRST_ALONE | KEEP_ALIVE, fade);
    }
    if flag(w, 580) {
        return if !flag(w, 575) { (LAYER_6 | KEEP_ALIVE, AT_ONCE) } else { (FIRST_ALONE | KEEP_ALIVE, q12(0.5)) };
    }
    if flag(w, 577) {
        let health = w.chars.list.first().map_or(0, |c| c.health);
        let layers = if health < q12(500.0) {
            LAYER_2 | LAYER_3 | LAYER_4 | LAYER_5 | LAYER_6 | KEEP_ALIVE
        } else {
            LAYER_4 | LAYER_6 | KEEP_ALIVE
        };
        return (layers, fade);
    }
    let mut layers = if flag(w, 591) { LAYER_2 | KEEP_ALIVE } else { KEEP_ALIVE };
    if flag(w, 592) {
        layers |= LAYER_3;
    }
    if flag(w, 593) {
        layers |= LAYER_4;
    }
    if flag(w, 575) {
        layers |= LAYER_5;
    }
    let fade = if flag(w, 576) { AT_ONCE } else { fade };
    if layers == KEEP_ALIVE {
        layers = FIRST_ALONE | KEEP_ALIVE;
    }
    (layers, fade)
}

/// Song 40 (after the fight): by the flags; while flag 577 or 591 is on, the layers follow the second layer's volume
/// (layers 3 and 4 the third character's flag, or the third and fourth layers' volumes); until the second layer is full,
/// layer 2 plays, the song's layers set up again (or the first layer full, the second at 1 of 127).
fn nowhere_last_song(w: &mut World, s: &mut Services<'_>, fade: i32) -> (u32, i32) {
    let mut fade = fade;
    if flag(w, 575) {
        return (1 | KEEP_ALIVE, q12(0.25));
    }
    if flag(w, 580) {
        return (FIRST_ALONE | KEEP_ALIVE, q12(2.0));
    }
    if flag(w, 578) {
        let mut layers = if !flag(w, 593) {
            fade = AT_ONCE;
            1 | KEEP_ALIVE
        } else {
            LAYER_6 | KEEP_ALIVE
        };
        if flag(w, 592) {
            layers |= if flag(w, 593) { LAYER_7 | LAYER_8 } else { LAYER_7 };
        }
        return (layers, fade);
    }
    if !(flag(w, 577) || flag(w, 591)) {
        return (FIRST_ALONE | KEEP_ALIVE, fade);
    }
    let volumes = w.sound.requests.layer_volumes;
    let full = |layer: usize| volumes[layer] as i32 == q12(1.0);
    if full(1) {
        let layers = if flag(w, 577) {
            fade = q12(1.0);
            if w.chars.list.get(2).map_or(0, |c| c.flags) & CHARACTER_FLAG_4 == 0 {
                LAYER_2 | KEEP_ALIVE
            } else {
                LAYER_2 | LAYER_3 | LAYER_4 | LAYER_5 | KEEP_ALIVE
            }
        } else {
            fade = q12(0.12);
            if full(2) {
                if full(3) { LAYER_2 | LAYER_3 | LAYER_4 | LAYER_5 | KEEP_ALIVE } else { LAYER_2 | LAYER_3 | LAYER_4 | KEEP_ALIVE }
            } else if flag(w, 576) {
                LAYER_2 | LAYER_3 | KEEP_ALIVE
            } else {
                LAYER_2 | KEEP_ALIVE
            }
        };
        return (layers, fade);
    }
    if flag(w, 577) {
        fade = AT_ONCE;
    }
    if !full(0) {
        if w.sound.requests.song_layers == 0 {
            requests::set_up_song_layers(w, s);
        } else {
            requests::set_layer(w, s, 0, 0x7F);
            requests::set_layer(w, s, 1, 1);
            w.sound.requests.layer_volumes[0] = q12(1.0) as i16;
            w.sound.requests.layer_volumes[1] = 32;
        }
    }
    (LAYER_2 | KEEP_ALIVE, fade)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    use crate::chars::testing::with_services;

    fn world(name: &str) -> World {
        let mut w = crate::chars::testing::world(crate::chars::testing::data());
        w.map.name = name.into();
        w.clock.delta_time = 136;
        w.clock.delta_time_raw = 136;
        w
    }

    fn run(w: &mut World, rule: Rule) {
        with_services(Path::new("/nonexistent"), |s| rule(w, s, 0));
    }

    /// Every place with a rule here is named once; the two with their own and Nowhere's have none.
    #[test]
    fn the_places() {
        assert!(of("map2_s00").is_some() && of("map6_s05").is_some() && of("map3_s05").is_some());
        assert!(of("map0_s00").is_none() && of("map7_s00").is_none() && of("map1_s04").is_none() && of("map2_s03").is_none());
    }

    /// A table beyond its end reads 0.
    #[test]
    fn a_room_past_the_table() {
        assert_eq!(at_room(&SEWER_ROOMS, 99), 0);
        assert_eq!(at_room(&SEWER_ROOMS, 5), 36);
    }

    /// The old town by room: dark or not, and layer 4 (8) wobbling.
    #[test]
    fn old_town_layers() {
        let mut w = world("map2_s00");
        w.save.room = 27;
        run(&mut w, old_town);
        assert_eq!(w.sound.requests.channel_volumes.len(), 8);
    }

    /// The roads' rule and the old town's read the running place's own tables, by the file's order: each of the seven
    /// places its own.
    #[test]
    fn the_place_tables() {
        use crate::records::maps::{LimitTable, Map, Music};
        let tables = (0..9u8).map(|i| LimitTable { limits: vec![i; 8] }).collect();
        let roads = Map { name: "map5_s02".into(), music_limit_tables: tables, ..crate::events::testing::map0_s00() };
        let mut w = crate::events::testing::world(roads);
        w.map.name = "map5_s02".into();
        assert_eq!(limit_table(&w, 3), Some([3; 8]));
        assert_eq!(limit_table(&w, 9), None);
        assert_eq!(place_limits(&w), None);
        for room in [1, 2, 10, 11, 17, 18, 6, 5, 19, 0] {
            w.save.room = room;
            run(&mut w, town_road);
        }
        let streets = Map {
            name: "map2_s00".into(),
            music: Music { limits: vec![128, 128, 128, 0, 128, 0, 0, 0], layer_flags: Vec::new() },
            ..crate::events::testing::map0_s00()
        };
        let mut w = crate::events::testing::world(streets);
        w.map.name = "map2_s00".into();
        assert_eq!(place_limits(&w), Some([128, 128, 128, 0, 128, 0, 0, 0]));
    }

    /// A limit changed stays until the place is entered again.
    #[test]
    fn a_changed_limit_stays() {
        let mut m = RoomMusic::default();
        m.set(0, 3, 77);
        let town = [128, 128, 128, 0, 128, 0, 0, 0];
        assert_eq!(m.limits(0, town)[3], 77);
        assert_eq!(m.limits(1, town)[3], 0);
        m.set(0, 3, 12);
        assert_eq!(m.limits(0, town)[3], 12);
    }

    /// The hospital's first room in the fog, before Kaufmann is met, by Harry's z on track 16.
    #[test]
    fn the_hospital_entrance() {
        let mut w = world("map3_s00");
        w.sound.requests.song = TRACK_16 as i8;
        w.save.room = 1;
        w.harry.position[2] = ENTRANCE_Z + 1;
        run(&mut w, hospital_fog);
        w.harry.position[2] = ENTRANCE_Z - 1;
        run(&mut w, hospital_fog);
    }

    /// On entering, the song by the flags (on track numbers the game names).
    #[test]
    fn the_songs_on_entering() {
        let mut w = world("map3_s00");
        with_services(Path::new("/nonexistent"), |s| hospital_fog(&mut w, s, 1));
        assert_eq!(w.sound.requests.map_song, TRACK_25);
        let mut w = world("map4_s04");
        with_services(Path::new("/nonexistent"), |s| hospital_other(&mut w, s, 1));
        assert_eq!(w.sound.requests.map_song, TRACK_8);
    }

    /// A road's room 5 takes track 6 on entering; another keeps its song.
    #[test]
    fn a_road_keeps_its_song() {
        let mut w = world("map0_s02");
        w.save.room = 2;
        road_song(&mut w);
        assert_eq!(w.sound.requests.map_song, 0);
        w.save.room = 5;
        road_song(&mut w);
        assert_eq!(w.sound.requests.map_song, TRACK_6);
    }

    /// Nowhere: the first rooms' layers by flag, the rooms' table with song 22's layers 2 and 3 swapped and the song's
    /// limits from the place's record, and flag 572 set once the Lisa song's layers aren't set up.
    #[test]
    fn nowhere_layers() {
        use crate::records::maps::{LimitTable, Map, RoomLayers};
        let mut rooms = vec![0u16; 38];
        rooms[9] = (LAYER_2 | LAYER_5) as u16;
        let tables = (0..5u8).map(|i| LimitTable { limits: vec![64 + i; 8] }).collect();
        let place = Map {
            name: "map7_s01".into(),
            music_limit_tables: tables,
            music_room_layers: vec![RoomLayers { layers: rooms }],
            ..crate::events::testing::map0_s00()
        };
        let mut w = crate::events::testing::world(place);
        w.map.name = "map7_s01".into();
        w.clock.delta_time = 136;
        w.clock.delta_time_raw = 136;
        w.harry.health = q12(100.0);
        // A song's layers set up (a row of the layer table).
        w.sound.requests.song_layers = 0x301;
        let play = |w: &mut World| with_services(Path::new("/nonexistent"), |s| nowhere(w, s));
        // Song 10 in room 1 after the film and before Lisa's scene ends: every layer in at once (the first plays
        // whenever its bit is not set); once her scene is over, the first alone.
        w.sound.requests.song = 10;
        w.save.room = 1;
        set_story_flag(&mut w, 476);
        play(&mut w);
        assert_eq!(w.sound.requests.layer_volumes[..3], [4096, 4096, 4096]);
        set_story_flag(&mut w, 471);
        play(&mut w);
        assert_eq!(w.sound.requests.layer_volumes[..3], [0, 0, 0]);
        // Song 22 in a room of the table: layer 2 plays as layer 3, layer 5 as it is, under the rooms' limits.
        w.sound.requests.song = 22;
        w.save.room = 9;
        w.sound.requests.layer_volumes = [0; 9];
        w.sound.requests.setup_step = 0;
        w.sound.requests.song_layers = 0x301;
        play(&mut w);
        let v = w.sound.requests.layer_volumes;
        assert!(v[1] == 0 && v[2] > 0 && v[4] > 0 && v[3] == 0);
        assert_eq!(limit_table(&w, NOWHERE_ROOMS), Some([66; 8]));
        // Song 4 in Lisa's room with 570 on and no layers set up: 572.
        w.sound.requests.song = 4;
        w.save.room = 20;
        set_story_flag(&mut w, 570);
        w.sound.requests.song_layers = 0;
        assert!(!flag(&w, 572));
        play(&mut w);
        assert!(flag(&w, 572));
    }
}
