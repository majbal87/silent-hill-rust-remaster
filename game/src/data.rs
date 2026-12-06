// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The game's tables from our records, by name (U1b): `GameData`, read once from the records the converter made from
//! the player's disc (`files/files`, `tables/tables`, `maps/maps` and `tables3d/tables3d`), each field by its name; and the song record (`songs/<NAME>`),
//! which the song reader takes from a load. No address, byte offset or place is kept: lists are their values, a file
//! is its number in the game's own numbering, a string is the game's text with its own codes.

use std::path::Path;

use engine::controller::Buttons;
use engine::mixer::ReverbSettings;
use engine::named::{Field, Named, Record, Visitor, read_record};

use crate::records::maps::Maps;
use crate::records::tables3d::Tables3d;

/// The file table's type of a picture, our own name; the converter writes it for every picture file.
pub const PICTURE: &str = "picture";

/// One file of the game's numbering.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileInfo {
    pub folder: String,
    pub name: String,
    /// Its type: our own name for a picture (`PICTURE`), a sound bank or a model, else the game's own (`KDT`, `BIN`,
    /// ...); empty for a file without one. The converter writes it.
    pub kind: String,
    /// Its size in bytes as the game's table gives it (whole 256-byte blocks).
    pub size: u32,
}

/// A sound effect: its tone, its bank and program (the game's 16-bit value holds the bank in its high byte, the program
/// in its low byte), its note, and the offset added to the effects volume for its loudness.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SoundEffect {
    pub tone: u8,
    pub bank: u8,
    pub program: u8,
    pub note: u8,
    pub volume_offset: i8,
}

/// A bank or song: its type and its file's number (-1: none).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AudioFile {
    pub kind: i8,
    pub file: i32,
}

/// The title's strings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TitleTexts {
    /// Load, continue, start, option, extra; how far left of the centre each starts.
    pub entries: Vec<Vec<u8>>,
    pub entry_offsets: Vec<u8>,
    /// Easy, normal, hard; how far left of the centre each starts.
    pub difficulties: Vec<Vec<u8>>,
    pub difficulty_offsets: Vec<u8>,
    /// The cursor's brackets, the blank before an entry not chosen, the line break.
    pub open: Vec<u8>,
    pub blank: Vec<u8>,
    pub close: Vec<u8>,
    pub new_line: Vec<u8>,
}

/// The Options' strings, with the screen position's, the Brightness's and the controller screen's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OptionsTexts {
    pub main_heading: Vec<u8>,
    /// Exit, Brightness Level, Controller Config, Screen Position, Vibration, Auto Load, Sound, BGM Volume, SE Volume.
    pub main_entries: Vec<Vec<u8>>,
    pub extra_heading: Vec<u8>,
    /// Weapon Control, Blood Color, View Control, Retreat Turn, Walk/Run Control, Auto Aiming, View Mode, Bullet
    /// Adjust.
    pub extra_entries: Vec<Vec<u8>>,
    /// On, off, stereo, monaural.
    pub main_settings: Vec<Vec<u8>>,
    /// Press, switch; normal, green, violet, black; an unused blank; normal, reverse; on, off; normal, self view;
    /// x1-x6.
    pub extra_settings: Vec<Vec<u8>>,
    pub position_x: Vec<u8>,
    pub position_y: Vec<u8>,
    pub brightness_level: Vec<u8>,
    /// Exit, types 1-3.
    pub presets: Vec<Vec<u8>>,
    /// The 14 actions' names.
    pub actions: Vec<Vec<u8>>,
}

/// The arrows' triangles (three corners' x and y) and their frames.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Arrows {
    /// Left and right of vibration, autoload, sound, music and effects volume.
    pub main: Vec<[i16; 6]>,
    pub main_frames: Vec<[i16; 6]>,
    /// Left and right of each extra option.
    pub extra: Vec<[i16; 6]>,
    pub extra_frames: Vec<[i16; 6]>,
    /// Up, down, left, right.
    pub position: Vec<[i16; 6]>,
    pub position_frames: Vec<[i16; 6]>,
    /// Left and right.
    pub brightness: Vec<[i16; 6]>,
    pub brightness_frames: Vec<[i16; 6]>,
}

/// A step of a vibration pattern (a pattern starts at the step of its own number): the next step (-1: none) and what
/// it does (`kind`: 0 a start, 1 a second part, 2 a strength curve, 3 the motors' control, 4 the motor at once), with
/// its values as the kind reads them. A start: not while one of its group runs (`only_one`), or the others of its
/// group stopped (`stop_others`); its mask set if `sets_mask` (a second part too); its group and the run's key (a
/// motor step too). A second part: the step its second run starts on (`second`). A curve and a motor step: the motor
/// (`actuator`) and the mask its level plays under; a curve's points from `curve` in the curves, its length (units),
/// the units a point, a point's width (0: a bit a point; 1-4 bytes) and whether a point blends to the next. A control
/// step: its `control` (0 on, 1 off, 2 held off, 3 let run, 4 every run stopped).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VibrationStep {
    pub next: i32,
    pub kind: u8,
    pub only_one: bool,
    pub stop_others: bool,
    pub sets_mask: bool,
    pub mask: u16,
    pub group: i32,
    pub key: i32,
    pub second: i32,
    pub actuator: u8,
    pub curve: i32,
    pub length: u32,
    pub per_point: u32,
    pub width: u32,
    pub blend: bool,
    pub control: u8,
}

/// The game's tables, by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameData {
    /// Every file, by the game's file number.
    pub files: Vec<FileInfo>,
    /// The file each record was made from (`<kind>/<name>`, the file's number), as the converter wrote them
    /// (`files/sources`): which file a read inside an event reads, and what the drawing reads with a load
    /// (files::drawn_with_their_files).
    pub sources: std::collections::BTreeMap<String, u32>,
    /// The 3 default button layouts, each the buttons of the 14 actions (enter, cancel, skip, action, aim, light,
    /// run, view, step left, step right, pause, item, map, option).
    pub default_controls: Vec<[Buttons; 14]>,
    /// The sine, 4096 a turn, 4.12 (the cosine is a quarter turn on).
    pub sine: Vec<i16>,
    /// The arc cosine of x / 1024 by x / 32 (34 steps, the angle in 4096ths of a turn).
    pub arc_cos: Vec<i16>,
    /// 2^-(x / 32) by x, 0-33, 4.12 (the sounds at a place's distance rule).
    pub exp2_neg: Vec<i16>,
    /// The area changes' 25 sound pairs: the sound on leaving and the sound on arriving.
    pub sound_pairs: Vec<[u16; 2]>,
    /// Each of the 12 notes of an octave at each 1/128 note above it (note x 128 + fine).
    pub pitches: Vec<u16>,
    /// The random pitch's offsets.
    pub random_pitches: Vec<i8>,
    /// The sound effects, by sound number less the first's.
    pub sound_effects: Vec<SoundEffect>,
    /// The game states' first sound tasks; each song's load and layer setup task; each ambience's load task.
    pub base_sound_tasks: Vec<u16>,
    pub song_loads: Vec<u16>,
    pub song_layer_setups: Vec<u16>,
    pub ambience_loads: Vec<u16>,
    /// The song layers' limits when none are given.
    pub song_layer_limits: Vec<u8>,
    /// For each layer setup, the layer each of a song's 16 channels belongs to (0: none).
    pub song_layers: Vec<Vec<u8>>,
    /// The banks and songs, each by its file.
    pub audio: Vec<AudioFile>,
    /// The reverb depth of each ambience bank.
    pub reverb_depths: Vec<u8>,
    /// The settings of each of the game's reverb types: (type, settings).
    pub reverb_settings: Vec<(i32, ReverbSettings)>,
    /// The intro movie's length in frames, and its other cut's (once an ending is reached).
    pub intro_frames: i32,
    pub intro_after_ending_frames: i32,
    /// The title mist's 256 colours by height: red, green, blue.
    pub mist_colours: Vec<[u8; 3]>,
    pub title: TitleTexts,
    pub options: OptionsTexts,
    pub arrows: Arrows,
    /// The vibration patterns' steps (pattern n starts at step n) and the strength curves' points, one after another.
    pub vibration_steps: Vec<VibrationStep>,
    pub vibration_curves: Vec<u8>,
    /// Each item's sort key in the inventory, from item 32 (game/src/items/inventory.rs `pack`).
    pub item_sort_keys: Vec<i8>,
    /// Each gun's magazine, by its attack (the item less 128).
    pub magazines: Vec<u8>,
    /// The attract mode's demos in their turn (the game's own list): each the file of its start and the file of its
    /// play, by number.
    pub demos: Vec<[i32; 2]>,
    /// The map kinds and each converted map (its events, points, texts, music, rooms and camera roads).
    pub maps: Maps,
    /// The 3D tables: the camera's constants and fallback roads, the light's and the character kinds'.
    pub tables3d: Tables3d,
    /// The paper maps' tables (the paper map screen).
    pub paper_maps: crate::records::paper_maps::PaperMaps,
    /// The items' names, descriptions and tilts, and the inventory screen's strings.
    pub item_texts: crate::records::items::ItemTexts,
    /// The staff roll and the results screen's strings.
    pub credits: crate::records::credits::Credits,
}

impl GameData {
    /// The converted maps as the game reads them: the disc's two misspellings corrected and Nowhere's live-wire event
    /// set for both of the plate's states (the original's bugs, fixed as the maps are read; the records keep the disc's).
    pub fn maps_as_read(mut maps: Maps) -> Maps {
        crate::text::correct_misspellings(&mut maps);
        crate::maps::places::map7_s01::live_wire_event_for_both_states(&mut maps);
        maps
    }

    /// Reads the tables from the records under `data` (`<app folder>/data`).
    pub fn read(data: &Path) -> std::io::Result<GameData> {
        let files: FilesRecord = read_record(data, "files")?;
        let sources: SourcesRecord = read_record(data, "sources")?;
        let t: TablesRecord = read_record(data, "tables")?;
        let maps = GameData::maps_as_read(Maps::read(data)?);
        let tables3d = Tables3d::read(data)?;
        let paper_maps = crate::records::paper_maps::PaperMaps::read(data)?;
        let credits = crate::records::credits::Credits::read(data)?;
        let texts = |list: Vec<TextRecord>| list.into_iter().map(|t| t.text).collect::<Vec<_>>();
        let corners = |list: Vec<TriangleRecord>| list.into_iter().map(|t| t.corners).collect::<Vec<_>>();
        Ok(GameData {
            files: files.files,
            sources: sources.sources.into_iter().map(|s| (s.record, s.file)).collect(),
            default_controls: t.default_controls.into_iter().map(|l| l.actions.map(Buttons)).collect(),
            sine: numbers(t.sine),
            arc_cos: numbers(t.arc_cos),
            exp2_neg: numbers(t.exp2_neg),
            sound_pairs: t.sound_pairs.into_iter().map(|p| [p.leaving, p.arriving]).collect(),
            pitches: numbers(t.pitches),
            random_pitches: numbers(t.random_pitches),
            sound_effects: t.sound_effects,
            base_sound_tasks: numbers(t.base_sound_tasks),
            song_loads: numbers(t.song_loads),
            song_layer_setups: numbers(t.song_layer_setups),
            ambience_loads: numbers(t.ambience_loads),
            song_layer_limits: t.song_layer_limits,
            song_layers: t.song_layers.into_iter().map(|l| l.channels).collect(),
            audio: t.audio,
            reverb_depths: t.reverb_depths,
            reverb_settings: t.reverb_settings.into_iter().map(|r| (r.kind, r.settings)).collect(),
            intro_frames: t.intro_frames,
            intro_after_ending_frames: t.intro_after_ending_frames,
            mist_colours: t.mist_colours.into_iter().map(|c| c.rgb).collect(),
            title: TitleTexts {
                entries: texts(t.title.entries),
                entry_offsets: t.title.entry_offsets,
                difficulties: texts(t.title.difficulties),
                difficulty_offsets: t.title.difficulty_offsets,
                open: t.title.open,
                blank: t.title.blank,
                close: t.title.close,
                new_line: t.title.new_line,
            },
            options: OptionsTexts {
                main_heading: t.options.main_heading,
                main_entries: texts(t.options.main_entries),
                extra_heading: t.options.extra_heading,
                extra_entries: texts(t.options.extra_entries),
                main_settings: texts(t.options.main_settings),
                extra_settings: texts(t.options.extra_settings),
                position_x: t.options.position_x,
                position_y: t.options.position_y,
                brightness_level: t.options.brightness_level,
                presets: texts(t.options.presets),
                actions: texts(t.options.actions),
            },
            arrows: Arrows {
                main: corners(t.arrows.main),
                main_frames: corners(t.arrows.main_frames),
                extra: corners(t.arrows.extra),
                extra_frames: corners(t.arrows.extra_frames),
                position: corners(t.arrows.position),
                position_frames: corners(t.arrows.position_frames),
                brightness: corners(t.arrows.brightness),
                brightness_frames: corners(t.arrows.brightness_frames),
            },
            vibration_steps: t.vibration_steps,
            vibration_curves: t.vibration_curves,
            item_sort_keys: numbers(t.item_sort_keys),
            magazines: t.magazines,
            demos: t.demos.into_iter().map(|d| [d.start_file, d.play_file]).collect(),
            maps,
            tables3d,
            paper_maps,
            credits,
            item_texts: crate::records::items::ItemTexts::read(data)?,
        })
    }

    /// The record name of file `number` from the file table: a picture's `pictures/FOLDER-NAME`, another file's
    /// `files/FOLDER-NAME` (a number the table does not hold: `files/file-<number>`).
    pub fn record_name(&self, number: i32) -> String {
        match usize::try_from(number).ok().and_then(|n| self.files.get(n)) {
            Some(f) => {
                let name = f.name.split_once('.').map_or(f.name.as_str(), |(n, _)| n);
                let kind = if f.kind == PICTURE { "pictures" } else { "files" };
                format!("{kind}/{}-{name}", f.folder)
            }
            None => format!("files/file-{number}"),
        }
    }

    /// The file record `record` (`<kind>/<name>`) was made from, its number and its entry; None for a record made
    /// from no file of the disc (our own).
    pub fn file_of_record(&self, record: &str) -> Option<(u32, &FileInfo)> {
        let n = *self.sources.get(record)?;
        self.files.get(n as usize).map(|f| (n, f))
    }

    /// The records made from file `file` (`<kind>/<name>`), in their names' order.
    pub fn records_of_file(&self, file: i32) -> impl Iterator<Item = &str> {
        self.sources.iter().filter(move |&(_, &f)| i64::from(f) == i64::from(file)).map(|(r, _)| r.as_str())
    }

    /// The file `number`'s name, if the game numbers such a file.
    pub fn file_name(&self, number: i32) -> Option<&str> {
        usize::try_from(number).ok().and_then(|n| self.files.get(n)).map(|f| f.name.as_str())
    }
}

/// A song (`songs/<NAME>`, the KDT file's name): its time base (ticks a beat) and its tracks, each its event stream
/// as the song holds it. Taken from a load by the song reader (U8a).
#[allow(dead_code)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Song {
    pub time_base: u32,
    pub tracks: Vec<SongTrack>,
}

/// One track of a song: its event stream.
#[allow(dead_code)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SongTrack {
    pub events: Vec<u8>,
}

impl Named for SongTrack {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.events.visit_field("events", v);
    }
}

impl Named for Song {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.time_base.visit_field("time_base", v);
        self.tracks.visit_field("tracks", v);
    }
}

impl Record for Song {
    const KIND: &'static str = "songs";
}

// ---- The records as written, by name ------------------------------------------------------------------------------

/// A number in a list.
#[derive(Clone, Copy, Debug, Default)]
struct Value<T>(T);

impl<T: Field> Named for Value<T> {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.0.visit_field("value", v);
    }
}

fn numbers<T>(list: Vec<Value<T>>) -> Vec<T> {
    list.into_iter().map(|v| v.0).collect()
}

impl Named for FileInfo {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.folder.visit_field("folder", v);
        self.name.visit_field("name", v);
        self.kind.visit_field("kind", v);
        self.size.visit_field("size", v);
    }
}

#[derive(Default)]
struct FilesRecord {
    files: Vec<FileInfo>,
}

impl Named for FilesRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.files.visit_field("files", v);
    }
}

impl Record for FilesRecord {
    const KIND: &'static str = "files";
}

/// The record `files/sources`: each record read through the file queue and its file's number.
#[derive(Default)]
struct SourcesRecord {
    sources: Vec<SourceRecord>,
}

#[derive(Default)]
struct SourceRecord {
    record: String,
    file: u32,
}

impl Named for SourceRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.record.visit_field("record", v);
        self.file.visit_field("file", v);
    }
}

impl Named for SourcesRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.sources.visit_field("sources", v);
    }
}

impl Record for SourcesRecord {
    const KIND: &'static str = "files";
}

#[derive(Default)]
struct LayoutRecord {
    actions: [u32; 14],
}

impl Named for LayoutRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.actions.visit_field("actions", v);
    }
}

impl Named for SoundEffect {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.tone.visit_field("tone", v);
        self.bank.visit_field("bank", v);
        self.program.visit_field("program", v);
        self.note.visit_field("note", v);
        self.volume_offset.visit_field("volume_offset", v);
    }
}

impl Named for VibrationStep {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.next.visit_field("next", v);
        self.kind.visit_field("kind", v);
        self.only_one.visit_field("only_one", v);
        self.stop_others.visit_field("stop_others", v);
        self.sets_mask.visit_field("sets_mask", v);
        self.mask.visit_field("mask", v);
        self.group.visit_field("group", v);
        self.key.visit_field("key", v);
        self.second.visit_field("second", v);
        self.actuator.visit_field("actuator", v);
        self.curve.visit_field("curve", v);
        self.length.visit_field("length", v);
        self.per_point.visit_field("per_point", v);
        self.width.visit_field("width", v);
        self.blend.visit_field("blend", v);
        self.control.visit_field("control", v);
    }
}

impl Named for AudioFile {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.kind.visit_field("kind", v);
        self.file.visit_field("file", v);
    }
}

/// The settings of one of the game's reverb types.
#[derive(Default)]
struct ReverbRecord {
    kind: i32,
    settings: ReverbSettings,
}

impl Named for ReverbRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.kind.visit_field("kind", v);
        self.settings.visit_field("settings", v);
    }
}

#[derive(Default)]
struct LayersRecord {
    channels: Vec<u8>,
}

impl Named for LayersRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.channels.visit_field("channels", v);
    }
}

#[derive(Default)]
struct ColourRecord {
    rgb: [u8; 3],
}

impl Named for ColourRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.rgb.visit_field("rgb", v);
    }
}

#[derive(Default)]
struct TextRecord {
    text: Vec<u8>,
}

impl Named for TextRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.text.visit_field("text", v);
    }
}

#[derive(Default)]
struct TriangleRecord {
    corners: [i16; 6],
}

impl Named for TriangleRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.corners.visit_field("corners", v);
    }
}

#[derive(Default)]
struct TitleRecord {
    entries: Vec<TextRecord>,
    entry_offsets: Vec<u8>,
    difficulties: Vec<TextRecord>,
    difficulty_offsets: Vec<u8>,
    open: Vec<u8>,
    blank: Vec<u8>,
    close: Vec<u8>,
    new_line: Vec<u8>,
}

impl Named for TitleRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.entries.visit_field("entries", v);
        self.entry_offsets.visit_field("entry_offsets", v);
        self.difficulties.visit_field("difficulties", v);
        self.difficulty_offsets.visit_field("difficulty_offsets", v);
        self.open.visit_field("open", v);
        self.blank.visit_field("blank", v);
        self.close.visit_field("close", v);
        self.new_line.visit_field("new_line", v);
    }
}

#[derive(Default)]
struct OptionsRecord {
    main_heading: Vec<u8>,
    main_entries: Vec<TextRecord>,
    extra_heading: Vec<u8>,
    extra_entries: Vec<TextRecord>,
    main_settings: Vec<TextRecord>,
    extra_settings: Vec<TextRecord>,
    position_x: Vec<u8>,
    position_y: Vec<u8>,
    brightness_level: Vec<u8>,
    presets: Vec<TextRecord>,
    actions: Vec<TextRecord>,
}

impl Named for OptionsRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.main_heading.visit_field("main_heading", v);
        self.main_entries.visit_field("main_entries", v);
        self.extra_heading.visit_field("extra_heading", v);
        self.extra_entries.visit_field("extra_entries", v);
        self.main_settings.visit_field("main_settings", v);
        self.extra_settings.visit_field("extra_settings", v);
        self.position_x.visit_field("position_x", v);
        self.position_y.visit_field("position_y", v);
        self.brightness_level.visit_field("brightness_level", v);
        self.presets.visit_field("presets", v);
        self.actions.visit_field("actions", v);
    }
}

#[derive(Default)]
struct ArrowsRecord {
    main: Vec<TriangleRecord>,
    main_frames: Vec<TriangleRecord>,
    extra: Vec<TriangleRecord>,
    extra_frames: Vec<TriangleRecord>,
    position: Vec<TriangleRecord>,
    position_frames: Vec<TriangleRecord>,
    brightness: Vec<TriangleRecord>,
    brightness_frames: Vec<TriangleRecord>,
}

impl Named for ArrowsRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.main.visit_field("main", v);
        self.main_frames.visit_field("main_frames", v);
        self.extra.visit_field("extra", v);
        self.extra_frames.visit_field("extra_frames", v);
        self.position.visit_field("position", v);
        self.position_frames.visit_field("position_frames", v);
        self.brightness.visit_field("brightness", v);
        self.brightness_frames.visit_field("brightness_frames", v);
    }
}

#[derive(Default)]
struct SoundPairRecord {
    leaving: u16,
    arriving: u16,
}

impl Named for SoundPairRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.leaving.visit_field("leaving", v);
        self.arriving.visit_field("arriving", v);
    }
}

#[derive(Default)]
struct DemoFilesRecord {
    start_file: i32,
    play_file: i32,
}

impl Named for DemoFilesRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.start_file.visit_field("start_file", v);
        self.play_file.visit_field("play_file", v);
    }
}

#[derive(Default)]
struct TablesRecord {
    demos: Vec<DemoFilesRecord>,
    default_controls: Vec<LayoutRecord>,
    sine: Vec<Value<i16>>,
    arc_cos: Vec<Value<i16>>,
    exp2_neg: Vec<Value<i16>>,
    sound_pairs: Vec<SoundPairRecord>,
    pitches: Vec<Value<u16>>,
    random_pitches: Vec<Value<i8>>,
    sound_effects: Vec<SoundEffect>,
    base_sound_tasks: Vec<Value<u16>>,
    song_loads: Vec<Value<u16>>,
    song_layer_setups: Vec<Value<u16>>,
    ambience_loads: Vec<Value<u16>>,
    song_layer_limits: Vec<u8>,
    song_layers: Vec<LayersRecord>,
    audio: Vec<AudioFile>,
    reverb_depths: Vec<u8>,
    reverb_settings: Vec<ReverbRecord>,
    intro_frames: i32,
    intro_after_ending_frames: i32,
    mist_colours: Vec<ColourRecord>,
    title: TitleRecord,
    options: OptionsRecord,
    arrows: ArrowsRecord,
    vibration_steps: Vec<VibrationStep>,
    vibration_curves: Vec<u8>,
    item_sort_keys: Vec<Value<i8>>,
    magazines: Vec<u8>,
}

impl Named for TablesRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.default_controls.visit_field("default_controls", v);
        self.sine.visit_field("sine", v);
        self.arc_cos.visit_field("arc_cos", v);
        self.exp2_neg.visit_field("exp2_neg", v);
        self.sound_pairs.visit_field("sound_pairs", v);
        self.pitches.visit_field("pitches", v);
        self.random_pitches.visit_field("random_pitches", v);
        self.sound_effects.visit_field("sound_effects", v);
        self.base_sound_tasks.visit_field("base_sound_tasks", v);
        self.song_loads.visit_field("song_loads", v);
        self.song_layer_setups.visit_field("song_layer_setups", v);
        self.ambience_loads.visit_field("ambience_loads", v);
        self.song_layer_limits.visit_field("song_layer_limits", v);
        self.song_layers.visit_field("song_layers", v);
        self.audio.visit_field("audio", v);
        self.reverb_depths.visit_field("reverb_depths", v);
        self.reverb_settings.visit_field("reverb_settings", v);
        self.intro_frames.visit_field("intro_frames", v);
        self.intro_after_ending_frames.visit_field("intro_after_ending_frames", v);
        self.mist_colours.visit_field("mist_colours", v);
        self.title.visit_field("title", v);
        self.options.visit_field("options", v);
        self.arrows.visit_field("arrows", v);
        self.vibration_steps.visit_field("vibration_steps", v);
        self.vibration_curves.visit_field("vibration_curves", v);
        self.item_sort_keys.visit_field("item_sort_keys", v);
        self.magazines.visit_field("magazines", v);
        self.demos.visit_field("demos", v);
    }
}

impl Record for TablesRecord {
    const KIND: &'static str = "tables";
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A song written and read back by name.
    #[test]
    fn a_song_by_name() {
        let dir = std::env::temp_dir().join(format!("sh-game-song-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut song = Song { time_base: 480, tracks: vec![SongTrack { events: vec![0, 0xF6, 0x10, 0xFF, 0] }] };
        engine::named::write_record(&dir, "A2", &mut song).unwrap();
        let back: Song = read_record(&dir, "A2").unwrap();
        assert_eq!(back, song);
        assert!(GameData::read(&dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
