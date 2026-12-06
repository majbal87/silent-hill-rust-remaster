// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Each map's own data, converted once and read by name (decision MAPDATA): the record `maps/maps` holds the map
//! kinds' infos (their chunk file, tag, flags, speed zones and water zones) and each converted map by its name (its
//! kind, its song and ambience, its light kind and weather, its events, points, message texts, music layers, room grid, named-rooms table, camera
//! roads, spawn points, spawn groups' kinds, the anim tables its characters play (each by its character's name), its own
//! Harry anim table, Harry's special animations there, its stalkers' collision-shape keyframes, how many short-effect
//! slots and blood pools it holds, its music limit tables and the layers each room plays, whether it runs its own
//! fire, smoke and water drops, its spawn sets, and the Air Screamer's tables where it holds a copy of its code; all
//! 43 places of the game). Every list is as long as
//! the file's own data makes it. Only values are kept: an event names its point by number, a map its kind by number;
//! what a value does is the game's (game/src/events, game/src/maps).

use std::path::Path;

use engine::named::{Field, Named, Record, Visitor, read_record};

/// The record: the map kinds' infos and the converted maps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Maps {
    /// Each map kind's info, by the kind's number.
    pub kinds: Vec<MapKind>,
    pub maps: Vec<Map>,
}

impl Maps {
    /// The record's name.
    pub const NAME: &'static str = "maps";

    /// Reads the record from the converted data folder.
    pub fn read(data: &Path) -> std::io::Result<Maps> {
        read_record(data, Self::NAME)
    }

    /// The map named `name` (`map0_s00`).
    pub fn map(&self, name: &str) -> Option<&Map> {
        self.maps.iter().find(|m| m.name == name)
    }
}

/// A map kind's info: the file of its chunks' shared models (-1: none), its tag (the chunk files' prefix: `THR`), its
/// flags (one or two chunks active at a time, indoors), the places where Harry may move faster and its water.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MapKind {
    pub chunk_models_file: i16,
    pub tag: String,
    pub flags: u8,
    pub speed_zones: Vec<SpeedZone>,
    pub water_zones: Vec<WaterZone>,
}

/// A box where Harry may move at speed kind `kind`; its bounds as the file holds them (16ths of a metre).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpeedZone {
    pub kind: i8,
    pub min_x: i16,
    pub max_x: i16,
    pub min_z: i16,
    pub max_z: i16,
}

/// A box of water: its kind (1: a surface that reflects), its surface's height and its bounds, as the file holds them
/// (16ths of a metre).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WaterZone {
    pub kind: u8,
    pub surface: i16,
    pub min_x: i16,
    pub max_x: i16,
    pub min_z: i16,
    pub max_z: i16,
}

/// One map: its name, its kind's number, its light kind and weather, its events, points and message texts, how many event functions its code has
/// (an event's function number picks the function at that place in the map module's own table), its music layers, its
/// room grid, its named-rooms table and its camera roads, the song and ambience it starts with, its spawn points and
/// spawn groups' kinds, the anim tables its characters play (each by its character's name), its own Harry anim table,
/// Harry's special animations and its stalkers' collision-shape keyframes, how many short-effect slots and blood pools
/// it holds, its music limit tables, whether it runs its own fire, smoke and water drops, and its spawn sets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Map {
    pub name: String,
    pub kind: i32,
    /// The map's song command: 0 keep the song playing, 1 the rooms pick theirs, else the song's number.
    pub song: i8,
    /// The map's ambience's number.
    pub ambience: u8,
    /// The map's light kind: which pair of light presets it is entered with, and its tint (decision LIGHTFRAME (1)).
    pub light_kind: i8,
    /// The map's weather: the same value the snow's particles read as the map's snow setting.
    pub weather: i8,
    pub events: Vec<Event>,
    pub event_functions: i32,
    pub points: Vec<Point>,
    pub messages: Vec<Message>,
    pub music: Music,
    /// The map's room grid (`rows` 0: the map has none, its code tells its rooms by places alone).
    pub rooms: RoomGrid,
    pub named_rooms: NamedRooms,
    /// The map's camera roads in the file's order: every road before the one marking the list's end (the mark itself
    /// is not kept).
    pub camera_roads: Vec<CameraRoad>,
    /// The map's collision triggers in the file's order: every box before the one marked last (the mark itself is
    /// not kept). Once a frame those near Harry lower the ceiling of the characters' moves (game/src/physics).
    pub triggers: Vec<Trigger>,
    /// The map's spawn points in the file's order: two groups of 16 (point i is in group `i >= 16`).
    pub spawns: Vec<SpawnPoint>,
    /// The kind of each spawn group's characters where a point names none, in the file's order (the game reads the
    /// first two).
    pub group_kinds: Vec<i8>,
    /// Each anim table the map's characters play from the map's file, in the order the map's facts name them
    /// (map0_s00: Cheryl's, then the stalker's), each its character's (`anim_characters`); each the table's entries by
    /// anim status.
    pub anim_tables: Vec<Vec<CharacterAnim>>,
    /// The map's own Harry anim table: his statuses from 76 on, by status, up to the map's first entry with no
    /// playback (empty: the map names none). Copied into Harry's table as the map is entered (game/src/harry).
    pub harry_anims: Vec<CharacterAnim>,
    /// Harry's special animations on the map, in the file's order: the entries before the table's end (at most 40;
    /// empty: the map names none). Harry's code looks for the first that stands for the status it asks
    /// (game/src/harry).
    pub harry_special_anims: Vec<SpecialAnim>,
    /// The stalkers' collision-shape keyframe tables (none: the map names none). Only read: the stalker's code picks
    /// a table and a row by its anim status (game/src/chars).
    pub stalker_shapes: Option<StalkerShapes>,
    /// How many short effects (blood drops and pools, the weapons' flashes) the map holds at once: with every slot
    /// taken a new one is not made (game/src/effects).
    pub effect_slots: u16,
    /// How many blood pools the map keeps on the ground: with the list full a new pool takes an old one's place.
    pub pool_slots: u16,
    /// Whose each anim table is, by its place in `anim_tables`: the character's name (`cheryl`, `stalker`, `air_screamer`,
    /// `groaner`, `romper`, `creeper`, `larval_stalker`, `puppet_nurse`, `puppet_doctor`, `split_head`, `bloodsucker`,
    /// `hanged_scratcher`, `floatstinger`, `twinfeeler`, `monster_cybil`, `flauros`, `parasite`, `incubator` (the fight),
    /// `incubator_cutscene`, `bloody_incubator`, `incubus`, `little_incubus`, `cybil`, `dahlia`, `kaufmann`, `lisa`,
    /// `bloody_lisa`, `alessa`, `ghost_child_alessa`, `ghost_doctor`, `cat`, `locker_dead_body`, and `harry_fight`, the
    /// park fight's Harry entries), so a character's code finds its table by name (`Map::anim_table`), never by order.
    pub anim_characters: Vec<String>,
    /// The anim table entries whose duration a speed function of their character's own code gives (those `variable`),
    /// each by character and entry with which of the character's speed functions it is; Harry's map table names none
    /// here (his entries all play at his own speed, game/src/harry).
    pub anim_speeds: Vec<AnimSpeed>,
    /// The music limit tables the map's room music picks from by room, in the file's order (empty: the map keeps one
    /// table, `music.limits`, or none).
    pub music_limit_tables: Vec<LimitTable>,
    /// The tables of the layers each room plays (the layers' bits, by room), in the file's order (empty: the map's
    /// room music picks its layers by its own code).
    pub music_room_layers: Vec<RoomLayers>,
    /// Whether the map runs its own fire, its own smoke and its own water drops (game/src/effects): the map's code
    /// drives each from its own values, so the file holds only that the map has it.
    pub fire: bool,
    pub smoke: bool,
    pub water_drops: bool,
    /// The spawn sets the map's code puts in place of its spawn points, in the file's order (each as `spawns`: two
    /// groups of 16); empty: the map keeps its spawn points.
    pub spawn_sets: Vec<SpawnSet>,
    /// The Air Screamer's tables (none: the map holds no copy of its code). Only read (game/src/chars/air_screamer).
    pub air_screamer: Option<AirScreamerTables>,
    /// The Groaner's tables (none: the map holds no copy of its code). Only read (game/src/chars/groaner.rs).
    pub groaner: Option<GroanerTables>,
    /// The tables each other kind's code reads beside its anim table (its collision-shape keyframes and its own
    /// numbers), for each kind the map holds a copy of (`Map::kind_tables`). Only read (game/src/chars).
    pub kind_tables: Vec<KindTables>,
}

/// A box of the map that lowers the ceiling: its corner and size on the ground plane in metres, its height in half
/// metres above 1.5 metres.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Trigger {
    pub x: i32,
    pub z: i32,
    pub size_x: u32,
    pub size_z: u32,
    pub height: u32,
}

/// What a kind's code reads from the place's file beside its anim table, each table by the name the kind's code reads
/// it through (the convert side's `kinds` lists where each lies): its collision-shape keyframes and its numbers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KindTables {
    pub character: String,
    pub shapes: Vec<KindShapes>,
    pub numbers: Vec<KindNumbers>,
}

/// One of a kind's collision-shape keyframe tables.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KindShapes {
    pub name: String,
    pub keyframes: Vec<ShapeKeyframe>,
}

/// One of a kind's tables of numbers (each number as the file holds it, widened).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KindNumbers {
    pub name: String,
    pub values: Vec<i32>,
}

impl KindTables {
    /// The collision-shape keyframes named `name`; the running code named one the file has, so none is a program error.
    pub fn shapes(&self, name: &str) -> &[ShapeKeyframe] {
        self.shapes.iter().find(|t| t.name == name).map_or_else(|| panic!("no {name} shape table for {}", self.character), |t| &t.keyframes)
    }

    /// The numbers named `name`.
    pub fn numbers(&self, name: &str) -> &[i32] {
        self.numbers.iter().find(|t| t.name == name).map_or_else(|| panic!("no {name} table for {}", self.character), |t| &t.values)
    }
}

/// The Air Screamer's tables, the same in every place that holds a copy of its code: its moves (each a speed a
/// movement channel aims for and how fast it gets there, 4096ths a second), what each keyframe of its animations says
/// (bits: 0 on the ground, 1 flying, 2 to 7 its stance, by keyframe number), its sounds (each a sound and its
/// loudness), its sight by the light (each a range in 4096ths of a metre and half its arc, 4096 a turn), its reach for
/// hearing Harry and for being drawn to him (each a radius and how far ahead of it the circle is), which drawing reach
/// it takes by its two choices (rows by its first choice, an entry by its intent), the points on its bones (each list
/// its own: the bite's, two claws', its body's; each point in 256ths of a metre with its bone), its collision box's
/// bottom and cylinder's radius by posture as it moves and at rest, and its model's scale for the large and the small
/// variant (4096ths).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AirScreamerTables {
    pub moves: Vec<ScreamerMove>,
    pub keyframe_flags: Vec<u32>,
    pub sounds: Vec<ScreamerSound>,
    pub sight: Vec<ScreamerSight>,
    pub hearing_reach: Vec<ScreamerReach>,
    pub drawing_reach: Vec<ScreamerReach>,
    pub drawing_choices: Vec<ReachChoices>,
    pub bone_points: Vec<BonePoints>,
    pub moving_shapes: Vec<PostureShape>,
    pub resting_shapes: Vec<PostureShape>,
    pub large_scale: [i32; 3],
    pub small_scale: [i32; 3],
    pub forward_moves: Vec<u8>,
}

/// The Groaner's tables in a place that holds a copy of its code: how far it sees Harry by the light (each: from any side,
/// and that much more straight ahead, 4096ths of a metre), its collision shape's keyframes by animation, what the place's
/// copy asks for differently from the others: how strongly it notices Harry (4096ths), and how much its pace is cut below
/// hard (the two values: before and after the story flag that speeds it up; none: not cut).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroanerTables {
    pub sight: Vec<GroanerSight>,
    pub shapes: GroanerShapes,
    pub notice: i32,
    pub pace_cuts: Option<[i32; 2]>,
}

/// How far the Groaner sees Harry in a light: from any side, and that much more straight ahead.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GroanerSight {
    pub range: i32,
    pub range_ahead: i32,
}

/// The Groaner's collision-shape keyframe tables, one per animation it plays (a recoil's last row is the one its end blends back
/// to the idle from).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroanerShapes {
    pub leap: Vec<ShapeKeyframe>,
    pub crouch: Vec<ShapeKeyframe>,
    pub to_leap: Vec<ShapeKeyframe>,
    pub run: Vec<ShapeKeyframe>,
    pub idle: Vec<ShapeKeyframe>,
    pub walk: Vec<ShapeKeyframe>,
    pub recoil_front: Vec<ShapeKeyframe>,
    pub recoil_right: Vec<ShapeKeyframe>,
    pub recoil_left: Vec<ShapeKeyframe>,
    pub to_stun_jump: Vec<ShapeKeyframe>,
    pub to_stun_right: Vec<ShapeKeyframe>,
    pub to_stun_left: Vec<ShapeKeyframe>,
    pub stun_jump: Vec<ShapeKeyframe>,
    pub stun_right: Vec<ShapeKeyframe>,
    pub stun_left: Vec<ShapeKeyframe>,
    pub death_jump: Vec<ShapeKeyframe>,
    pub death_right: Vec<ShapeKeyframe>,
    pub death_left: Vec<ShapeKeyframe>,
}

/// One of the Air Screamer's moves: the speed a channel aims for and how fast it gets there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreamerMove {
    pub target: i32,
    pub rate: i32,
}

/// One of the Air Screamer's sounds: the sound and its loudness.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreamerSound {
    pub sound: u16,
    pub loudness: u8,
}

/// How far the Air Screamer sees and half its arc.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreamerSight {
    pub range: u16,
    pub half_arc: u16,
}

/// A reach of the Air Screamer's: a circle's radius and how far ahead of it the circle is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreamerReach {
    pub radius: u16,
    pub ahead: u16,
}

/// One row of the Air Screamer's drawing-reach choices: the entry of `drawing_reach` for each intent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReachChoices {
    pub entries: Vec<u8>,
}

/// A list of points on a model's bones, each with its bone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BonePoints {
    pub points: Vec<BonePoint>,
}

/// A point on a bone (256ths of a metre in the bone's system).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BonePoint {
    pub x: i16,
    pub y: i16,
    pub z: i16,
    pub bone: i16,
}

/// A posture's collision box bottom and cylinder radius (4096ths of a metre).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PostureShape {
    pub bottom: i16,
    pub radius: i16,
}

impl Map {
    /// The tables of the character named `character` (`Map::kind_tables`), none where the map holds no copy of its code.
    pub fn kind_tables(&self, character: &str) -> Option<&KindTables> {
        self.kind_tables.iter().find(|t| t.character == character)
    }

    /// The anim table of the character named `character` (`Map::anim_characters`), none where the map has none.
    pub fn anim_table(&self, character: &str) -> Option<&[CharacterAnim]> {
        let i = self.anim_characters.iter().position(|c| c == character)?;
        self.anim_tables.get(i).map(Vec::as_slice)
    }

    /// Which of `character`'s speed functions gives the duration of its anim table's entry `entry` (none: the
    /// entry's duration is its own, or the map has no such entry).
    pub fn anim_speed(&self, character: &str, entry: usize) -> Option<u8> {
        self.anim_speeds.iter().find(|s| s.character == character && s.entry as usize == entry).map(|s| s.speed)
    }
}

/// An anim table entry whose duration a speed function of its character's own code gives: the character, the entry
/// (its anim status) and which of the character's speed functions (1 its first, 2 its second, as the character's code
/// names them: the Air Screamer's 1 is its blends' and take-offs' speed, its 2 its moving speed).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnimSpeed {
    pub character: String,
    pub entry: u8,
    pub speed: u8,
}

/// One music limit table: each layer's volume limit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LimitTable {
    pub limits: Vec<u8>,
}

/// The layers each room plays: the layers' bits, by room (the song's own: which bit is which layer is the place's code).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoomLayers {
    pub layers: Vec<u16>,
}

/// One spawn set: its spawn points, as the map's own (two groups of 16), and the save's enemy word the place keeps the
/// set's enemies in (the place's file's table of it, a byte a set).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpawnSet {
    pub points: Vec<SpawnPoint>,
    pub save_word: u8,
}

/// The stalker's collision-shape keyframe tables, each a list the game's code reads through one name: named by the
/// first keyframe the game plays through it (`from_`) or by the status that sets it (`pose_`), as long as the game's
/// own animation data makes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StalkerShapes {
    pub base: Vec<ShapeKeyframe>,
    pub from_353: Vec<ShapeKeyframe>,
    pub from_339: Vec<ShapeKeyframe>,
    pub from_346: Vec<ShapeKeyframe>,
    pub from_362: Vec<ShapeKeyframe>,
    pub from_378: Vec<ShapeKeyframe>,
    pub from_96: Vec<ShapeKeyframe>,
    pub from_394: Vec<ShapeKeyframe>,
    pub from_407: Vec<ShapeKeyframe>,
    pub pose_52: Vec<ShapeKeyframe>,
    pub pose_34: Vec<ShapeKeyframe>,
    pub pose_36: Vec<ShapeKeyframe>,
    pub from_427: Vec<ShapeKeyframe>,
    pub from_461: Vec<ShapeKeyframe>,
    pub from_50: Vec<ShapeKeyframe>,
    pub from_129: Vec<ShapeKeyframe>,
    pub from_158: Vec<ShapeKeyframe>,
    pub from_0: Vec<ShapeKeyframe>,
    pub from_4: Vec<ShapeKeyframe>,
    pub from_20: Vec<ShapeKeyframe>,
    pub from_477: Vec<ShapeKeyframe>,
}

/// One keyframe of a character's collision shape (4096ths of a metre): its box (top, bottom, height, offset_y), its
/// cylinder's radius and extent, and where the box and the cylinder sit from its place on the ground (x and z).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShapeKeyframe {
    pub top: i16,
    pub bottom: i16,
    pub height: i16,
    pub offset_y: i16,
    pub radius: i16,
    pub extent: i16,
    pub box_offset_x: i16,
    pub box_offset_z: i16,
    pub cylinder_offset_x: i16,
    pub cylinder_offset_z: i16,
}

/// One of Harry's special animations on a map: the packed anim status he plays, the packed status it stands for, and
/// its start and end keyframes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpecialAnim {
    pub status: i16,
    pub stands_for: i16,
    pub start_keyframe: i16,
    pub end_keyframe: i16,
}

/// A spawn point: where (x and z, 4096ths of a metre), which character (0: its group's kind), its heading (256ths of
/// a turn), its spawn flags (0: unused) and the lowest difficulty it spawns at (-1: every one).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpawnPoint {
    pub x: i32,
    pub z: i32,
    pub kind: i8,
    pub heading: u8,
    pub flags: i8,
    pub min_difficulty: i8,
}

/// How one anim status of a character plays: its playback (`ONCE`, `LOOP`, `BLEND_LINEAR`, or `NONE` for an entry
/// that names none), its status and the status it links to when done, whether its duration is variable (only in
/// Harry's base table: it plays at Harry's own speed, game/src/harry), its duration (4096ths of a keyframe per second
/// at 30 frames a second; 0 where variable) and its keyframe range (the start sometimes -1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CharacterAnim {
    pub playback: u8,
    pub status: u8,
    pub link_status: u8,
    pub variable: bool,
    pub duration: i32,
    pub start_keyframe: i16,
    pub end_keyframe: i16,
}

impl CharacterAnim {
    /// The playbacks: once, in a loop, a linear blend, none (the entry names no playback).
    pub const ONCE: u8 = 0;
    pub const LOOP: u8 = 1;
    pub const BLEND_LINEAR: u8 = 2;
    pub const NONE: u8 = 3;
}

/// A camera road: the box the camera takes it in and the switch box around it, and how the camera moves there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CameraRoad {
    pub switch_area: RoadArea,
    pub area: RoadArea,
    /// The road's flags (warp in and out, no front swing, limit looking up, with or without an enemy near, merging).
    pub flags: u8,
    /// How big the place is: 0 tiny, 1 small, 2 wide, 3 outdoors.
    pub size: u8,
    /// The road's kind: 0 a road, 1 an effect, 2 an event.
    pub kind: u8,
    /// How the look point's height moves.
    pub height_mode: u8,
    /// The look point's highest and lowest heights (16ths of a metre times 16; Y down).
    pub max_y: i8,
    pub min_y: i8,
    /// How far above the subject's bottom the camera looks.
    pub look_height: i8,
    /// The lens flare there.
    pub lens_flare: u8,
    /// How the camera moves there (0 chase).
    pub mode: i8,
    /// Two angles (4096ths of a turn over 16): a fixed road's pitch and yaw, or the headings a settling camera may face.
    pub angle_x: i8,
    pub angle_y: i8,
}

/// A road's box, as the file holds it (16ths of a metre).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoadArea {
    pub min_x: i16,
    pub max_x: i16,
    pub min_z: i16,
    pub max_z: i16,
}

/// An event of the map, as its table holds it: the story flag it needs (0: none) and the one it sets when done (0:
/// none), how it triggers (0 every frame, 1 in a box, 2 facing a point, 3 facing in a turned box, 4 in a turned box)
/// and how it starts (0 by itself, 1 not again while it runs, 2 on the action button, 3 by an item), its point's number, the
/// item it needs, the play state it asks for and its parameter (for an event function, the function's number), its
/// transition flags, its sound pair, whether it runs on the camera's rail, and the map it leads to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Event {
    pub needed_flag: i16,
    pub done_flag: i16,
    pub trigger: i8,
    pub start: u8,
    pub point: u8,
    pub needed_item: u8,
    pub play_state: u8,
    pub parameter: u8,
    pub transition_flags: u8,
    pub sound_pair: u8,
    pub camera_rail: bool,
    pub map: u8,
}

/// A point of the map: where it is (x and z, 4096ths of a metre), the paper map of its part of town, its room's music,
/// its loading screen, and its two trigger parameters (often a heading and a size).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub z: i32,
    pub paper_map: u8,
    pub room_music: u8,
    pub loading_screen: u8,
    pub parameter_0: u8,
    pub parameter_1: u8,
}

/// A message of the map: its text with the game's own codes (0 and 1 are "Yes" and "No").
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Message {
    pub text: Vec<u8>,
}

/// The map's music layers: each layer's volume limit, and the story flag that turns each layer on (by the layer's
/// number; entry 0 is the base layer's and unused).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Music {
    pub limits: Vec<u8>,
    pub layer_flags: Vec<LayerFlag>,
}

/// The story flag of one music layer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayerFlag {
    pub flag: i16,
}

/// The map's room grid: 40-metre cells over its bounds (metres), each naming its room (0: none); a cell's place is
/// its column (by x) times `rows` plus its row (by z).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoomGrid {
    pub min_x: i32,
    pub max_x: i32,
    pub min_z: i32,
    pub max_z: i32,
    pub rows: i32,
    pub cells: Vec<u8>,
}

impl RoomGrid {
    /// The room of the cell at column `column`, row `row` (0: off the grid).
    pub fn room(&self, column: i32, row: i32) -> u8 {
        if row < 0 || row >= self.rows || column < 0 {
            return 0;
        }
        self.cells.get((column * self.rows + row) as usize).copied().unwrap_or(0)
    }
}

/// The map's named-rooms table, read by the map's room hook before the room grid (0: none named there, then the grid
/// names the room); a cell's place is its column times `rows` plus its row. Empty: the map has no such table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NamedRooms {
    pub rows: i32,
    pub cells: Vec<u8>,
}

impl NamedRooms {
    /// The room of the cell at column `column`, row `row` (0: none named).
    pub fn room(&self, column: i32, row: i32) -> u8 {
        if row < 0 || row >= self.rows || column < 0 {
            return 0;
        }
        self.cells.get((column * self.rows + row) as usize).copied().unwrap_or(0)
    }
}

impl Named for Maps {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.kinds.visit_field("kinds", v);
        self.maps.visit_field("maps", v);
    }
}

impl Record for Maps {
    const KIND: &'static str = "maps";
}

impl Named for MapKind {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.chunk_models_file.visit_field("chunk_models_file", v);
        self.tag.visit_field("tag", v);
        self.flags.visit_field("flags", v);
        self.speed_zones.visit_field("speed_zones", v);
        self.water_zones.visit_field("water_zones", v);
    }
}

impl Named for SpeedZone {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.kind.visit_field("kind", v);
        self.min_x.visit_field("min_x", v);
        self.max_x.visit_field("max_x", v);
        self.min_z.visit_field("min_z", v);
        self.max_z.visit_field("max_z", v);
    }
}

impl Named for WaterZone {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.kind.visit_field("kind", v);
        self.surface.visit_field("surface", v);
        self.min_x.visit_field("min_x", v);
        self.max_x.visit_field("max_x", v);
        self.min_z.visit_field("min_z", v);
        self.max_z.visit_field("max_z", v);
    }
}

impl Named for Map {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.name.visit_field("name", v);
        self.kind.visit_field("kind", v);
        self.song.visit_field("song", v);
        self.ambience.visit_field("ambience", v);
        self.light_kind.visit_field("light_kind", v);
        self.weather.visit_field("weather", v);
        self.events.visit_field("events", v);
        self.event_functions.visit_field("event_functions", v);
        self.points.visit_field("points", v);
        self.messages.visit_field("messages", v);
        self.music.visit_field("music", v);
        self.rooms.visit_field("rooms", v);
        self.named_rooms.visit_field("named_rooms", v);
        self.camera_roads.visit_field("camera_roads", v);
        self.triggers.visit_field("triggers", v);
        self.spawns.visit_field("spawns", v);
        // A list of numbers, and a list of lists: each element under its list's name.
        let mut len = self.group_kinds.len();
        v.list("group_kinds", &mut len);
        self.group_kinds.resize(len, 0);
        for kind in self.group_kinds.iter_mut() {
            kind.visit_field("group_kinds", v);
        }
        let mut len = self.anim_tables.len();
        v.list("anim_tables", &mut len);
        self.anim_tables.resize_with(len, Vec::new);
        for table in self.anim_tables.iter_mut() {
            table.visit_field("anim_tables", v);
        }
        self.harry_anims.visit_field("harry_anims", v);
        self.harry_special_anims.visit_field("harry_special_anims", v);
        // An optional table set: a list of none or one.
        let mut len = self.stalker_shapes.is_some() as usize;
        v.list("stalker_shapes", &mut len);
        match len {
            0 => self.stalker_shapes = None,
            _ => self.stalker_shapes.get_or_insert_with(StalkerShapes::default).visit_field("stalker_shapes", v),
        }
        self.effect_slots.visit_field("effect_slots", v);
        self.pool_slots.visit_field("pool_slots", v);
        self.anim_characters.visit_field("anim_characters", v);
        self.anim_speeds.visit_field("anim_speeds", v);
        self.music_limit_tables.visit_field("music_limit_tables", v);
        self.music_room_layers.visit_field("music_room_layers", v);
        self.fire.visit_field("fire", v);
        self.smoke.visit_field("smoke", v);
        self.water_drops.visit_field("water_drops", v);
        self.spawn_sets.visit_field("spawn_sets", v);
        self.air_screamer.visit_field("air_screamer", v);
        self.groaner.visit_field("groaner", v);
        self.kind_tables.visit_field("kind_tables", v);
    }
}

impl Named for KindTables {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.character.visit_field("character", v);
        self.shapes.visit_field("shapes", v);
        self.numbers.visit_field("numbers", v);
    }
}

impl Named for KindShapes {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.name.visit_field("name", v);
        self.keyframes.visit_field("keyframes", v);
    }
}

impl Named for KindNumbers {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.name.visit_field("name", v);
        self.values.visit_field("values", v);
    }
}

impl Named for GroanerTables {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.sight.visit_field("sight", v);
        self.shapes.visit_field("shapes", v);
        self.notice.visit_field("notice", v);
        self.pace_cuts.visit_field("pace_cuts", v);
    }
}

impl Named for GroanerSight {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.range.visit_field("range", v);
        self.range_ahead.visit_field("range_ahead", v);
    }
}

impl Named for GroanerShapes {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.leap.visit_field("leap", v);
        self.crouch.visit_field("crouch", v);
        self.to_leap.visit_field("to_leap", v);
        self.run.visit_field("run", v);
        self.idle.visit_field("idle", v);
        self.walk.visit_field("walk", v);
        self.recoil_front.visit_field("recoil_front", v);
        self.recoil_right.visit_field("recoil_right", v);
        self.recoil_left.visit_field("recoil_left", v);
        self.to_stun_jump.visit_field("to_stun_jump", v);
        self.to_stun_right.visit_field("to_stun_right", v);
        self.to_stun_left.visit_field("to_stun_left", v);
        self.stun_jump.visit_field("stun_jump", v);
        self.stun_right.visit_field("stun_right", v);
        self.stun_left.visit_field("stun_left", v);
        self.death_jump.visit_field("death_jump", v);
        self.death_right.visit_field("death_right", v);
        self.death_left.visit_field("death_left", v);
    }
}

impl Named for AirScreamerTables {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.moves.visit_field("moves", v);
        self.keyframe_flags.visit_field("keyframe_flags", v);
        self.sounds.visit_field("sounds", v);
        self.sight.visit_field("sight", v);
        self.hearing_reach.visit_field("hearing_reach", v);
        self.drawing_reach.visit_field("drawing_reach", v);
        self.drawing_choices.visit_field("drawing_choices", v);
        self.bone_points.visit_field("bone_points", v);
        self.moving_shapes.visit_field("moving_shapes", v);
        self.resting_shapes.visit_field("resting_shapes", v);
        self.large_scale.visit_field("large_scale", v);
        self.small_scale.visit_field("small_scale", v);
        self.forward_moves.visit_field("forward_moves", v);
    }
}

impl Named for ScreamerMove {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.target.visit_field("target", v);
        self.rate.visit_field("rate", v);
    }
}

impl Named for ScreamerSound {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.sound.visit_field("sound", v);
        self.loudness.visit_field("loudness", v);
    }
}

impl Named for ScreamerSight {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.range.visit_field("range", v);
        self.half_arc.visit_field("half_arc", v);
    }
}

impl Named for ScreamerReach {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.radius.visit_field("radius", v);
        self.ahead.visit_field("ahead", v);
    }
}

impl Named for ReachChoices {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.entries.visit_field("entries", v);
    }
}

impl Named for BonePoints {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.points.visit_field("points", v);
    }
}

impl Named for BonePoint {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.x.visit_field("x", v);
        self.y.visit_field("y", v);
        self.z.visit_field("z", v);
        self.bone.visit_field("bone", v);
    }
}

impl Named for PostureShape {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.bottom.visit_field("bottom", v);
        self.radius.visit_field("radius", v);
    }
}

impl Named for AnimSpeed {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.character.visit_field("character", v);
        self.entry.visit_field("entry", v);
        self.speed.visit_field("speed", v);
    }
}

impl Named for LimitTable {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.limits.visit_field("limits", v);
    }
}

impl Named for RoomLayers {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.layers.visit_field("layers", v);
    }
}

impl Named for SpawnSet {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.points.visit_field("points", v);
        self.save_word.visit_field("save_word", v);
    }
}

impl Named for StalkerShapes {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.base.visit_field("base", v);
        self.from_353.visit_field("from_353", v);
        self.from_339.visit_field("from_339", v);
        self.from_346.visit_field("from_346", v);
        self.from_362.visit_field("from_362", v);
        self.from_378.visit_field("from_378", v);
        self.from_96.visit_field("from_96", v);
        self.from_394.visit_field("from_394", v);
        self.from_407.visit_field("from_407", v);
        self.pose_52.visit_field("pose_52", v);
        self.pose_34.visit_field("pose_34", v);
        self.pose_36.visit_field("pose_36", v);
        self.from_427.visit_field("from_427", v);
        self.from_461.visit_field("from_461", v);
        self.from_50.visit_field("from_50", v);
        self.from_129.visit_field("from_129", v);
        self.from_158.visit_field("from_158", v);
        self.from_0.visit_field("from_0", v);
        self.from_4.visit_field("from_4", v);
        self.from_20.visit_field("from_20", v);
        self.from_477.visit_field("from_477", v);
    }
}

impl Named for ShapeKeyframe {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.top.visit_field("top", v);
        self.bottom.visit_field("bottom", v);
        self.height.visit_field("height", v);
        self.offset_y.visit_field("offset_y", v);
        self.radius.visit_field("radius", v);
        self.extent.visit_field("extent", v);
        self.box_offset_x.visit_field("box_offset_x", v);
        self.box_offset_z.visit_field("box_offset_z", v);
        self.cylinder_offset_x.visit_field("cylinder_offset_x", v);
        self.cylinder_offset_z.visit_field("cylinder_offset_z", v);
    }
}

impl Named for SpecialAnim {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.status.visit_field("status", v);
        self.stands_for.visit_field("stands_for", v);
        self.start_keyframe.visit_field("start_keyframe", v);
        self.end_keyframe.visit_field("end_keyframe", v);
    }
}

impl Named for Trigger {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.x.visit_field("x", v);
        self.z.visit_field("z", v);
        self.size_x.visit_field("size_x", v);
        self.size_z.visit_field("size_z", v);
        self.height.visit_field("height", v);
    }
}

impl Named for SpawnPoint {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.x.visit_field("x", v);
        self.z.visit_field("z", v);
        self.kind.visit_field("kind", v);
        self.heading.visit_field("heading", v);
        self.flags.visit_field("flags", v);
        self.min_difficulty.visit_field("min_difficulty", v);
    }
}

impl Named for CharacterAnim {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.playback.visit_field("playback", v);
        self.status.visit_field("status", v);
        self.link_status.visit_field("link_status", v);
        self.variable.visit_field("variable", v);
        self.duration.visit_field("duration", v);
        self.start_keyframe.visit_field("start_keyframe", v);
        self.end_keyframe.visit_field("end_keyframe", v);
    }
}

impl Named for CameraRoad {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.switch_area.visit_field("switch_area", v);
        self.area.visit_field("area", v);
        self.flags.visit_field("flags", v);
        self.size.visit_field("size", v);
        self.kind.visit_field("kind", v);
        self.height_mode.visit_field("height_mode", v);
        self.max_y.visit_field("max_y", v);
        self.min_y.visit_field("min_y", v);
        self.look_height.visit_field("look_height", v);
        self.lens_flare.visit_field("lens_flare", v);
        self.mode.visit_field("mode", v);
        self.angle_x.visit_field("angle_x", v);
        self.angle_y.visit_field("angle_y", v);
    }
}

impl Named for RoadArea {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.min_x.visit_field("min_x", v);
        self.max_x.visit_field("max_x", v);
        self.min_z.visit_field("min_z", v);
        self.max_z.visit_field("max_z", v);
    }
}

impl Named for Event {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.needed_flag.visit_field("needed_flag", v);
        self.done_flag.visit_field("done_flag", v);
        self.trigger.visit_field("trigger", v);
        self.start.visit_field("start", v);
        self.point.visit_field("point", v);
        self.needed_item.visit_field("needed_item", v);
        self.play_state.visit_field("play_state", v);
        self.parameter.visit_field("parameter", v);
        self.transition_flags.visit_field("transition_flags", v);
        self.sound_pair.visit_field("sound_pair", v);
        self.camera_rail.visit_field("camera_rail", v);
        self.map.visit_field("map", v);
    }
}

impl Named for Point {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.x.visit_field("x", v);
        self.z.visit_field("z", v);
        self.paper_map.visit_field("paper_map", v);
        self.room_music.visit_field("room_music", v);
        self.loading_screen.visit_field("loading_screen", v);
        self.parameter_0.visit_field("parameter_0", v);
        self.parameter_1.visit_field("parameter_1", v);
    }
}

impl Named for Message {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.text.visit_field("text", v);
    }
}

impl Named for Music {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.limits.visit_field("limits", v);
        self.layer_flags.visit_field("layer_flags", v);
    }
}

impl Named for LayerFlag {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.flag.visit_field("flag", v);
    }
}

impl Named for RoomGrid {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.min_x.visit_field("min_x", v);
        self.max_x.visit_field("max_x", v);
        self.min_z.visit_field("min_z", v);
        self.max_z.visit_field("max_z", v);
        self.rows.visit_field("rows", v);
        self.cells.visit_field("cells", v);
    }
}

impl Named for NamedRooms {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.rows.visit_field("rows", v);
        self.cells.visit_field("cells", v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(status: u8, variable: bool) -> CharacterAnim {
        CharacterAnim { status, variable, ..CharacterAnim::default() }
    }

    /// A character's table and its speeds are found by its name, wherever the table sits.
    #[test]
    fn tables_by_name() {
        let map = Map {
            anim_tables: vec![vec![entry(0, false), entry(1, true)], vec![entry(0, false)]],
            anim_characters: vec!["air_screamer".into(), "cybil".into()],
            anim_speeds: vec![AnimSpeed { character: "air_screamer".into(), entry: 1, speed: 2 }],
            ..Map::default()
        };
        assert_eq!(map.anim_table("cybil"), Some(&[entry(0, false)][..]));
        assert_eq!(map.anim_table("air_screamer").map(<[_]>::len), Some(2));
        assert_eq!(map.anim_table("groaner"), None);
        assert_eq!((map.anim_speed("air_screamer", 1), map.anim_speed("air_screamer", 0)), (Some(2), None));
        assert_eq!(map.anim_speed("cybil", 1), None);
    }

    /// The record with every new field goes to bytes and back the same.
    #[test]
    fn read_back() {
        let data = std::env::temp_dir().join(format!("sh-records-maps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let point = SpawnPoint { x: 1, z: 2, kind: 3, heading: 4, flags: 5, min_difficulty: -1 };
        let mut maps = Maps {
            kinds: vec![MapKind { tag: "THR".into(), ..MapKind::default() }],
            maps: vec![Map {
                name: "map2_s00".into(),
                anim_tables: vec![vec![entry(21, true)]],
                anim_characters: vec!["air_screamer".into()],
                anim_speeds: vec![AnimSpeed { character: "air_screamer".into(), entry: 0, speed: 2 }],
                music_limit_tables: vec![LimitTable { limits: vec![128, 96, 0, 0, 0, 0, 0, 0] }],
                fire: true,
                water_drops: true,
                spawn_sets: vec![SpawnSet { points: vec![point; 32], save_word: 1 }],
                ..Map::default()
            }],
        };
        engine::named::write_record(&data, Maps::NAME, &mut maps).unwrap();
        assert_eq!(Maps::read(&data).unwrap(), maps);
        let _ = std::fs::remove_dir_all(&data);
    }
}
