// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The 3D tables the game reads, converted once and read by name (decisions FEEL, LIGHT): the record
//! `tables3d/tables3d` holds the camera's constants (its automatic movement and turning, the turning from the
//! subject's eyes, the radii kept clear, the settling pitches), the light's presets and the pairs a map kind picks from,
//! the spotlight's view distances, the light's fall-off shape, the fog's curve, and each character kind's files and
//! drawing values, the lamps' glows' shapes (decision GLOWS), Harry's base anim table (decision HARRYANIMS), and
//! Harry's keyframe tables and the attack kinds (decision HARRYTABLES), and the weapons' tables (their infos, anim
//! entries and keyframe entries, the sectors' angles the guns' spread turns by). Only values are kept; what they do is the
//! game's (game/src/camera, game/src/scene, game/src/map, game/src/harry, game/src/combat).

use std::path::Path;

use engine::named::{Field, Named, Record, Visitor, read_record};

use super::maps::{CameraRoad, CharacterAnim, RoadArea};

/// The record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tables3d {
    pub camera: CameraTables,
    pub light: LightTables,
    /// Each character kind's files and drawing values, by the kind's number.
    pub characters: Vec<CharacterKind>,
    /// The lamps' glows' shapes.
    pub glows: GlowTables,
    /// Harry's base anim table: his statuses 0-55, by status. Its variable entries (5, 7, 9, 55) play at Harry's own
    /// speed (game/src/harry), their duration 0.
    pub harry_anims: Vec<CharacterAnim>,
    /// Harry's tables by keyframe, each its own length.
    pub harry_keyframes: HarryKeyframes,
    /// The attack kinds, by the attack's number (Harry's weapons' and the enemies' attacks alike).
    pub attack_kinds: Vec<AttackKind>,
    /// The weapons' infos, by the info's number (0 no weapon; game/src/combat/weapons.rs names each weapon's).
    pub weapon_infos: Vec<WeaponInfo>,
    /// Every weapon's anim entries, 20 a weapon (Harry's statuses 56-75 while he holds it), in the infos' order.
    pub weapon_anims: Vec<CharacterAnim>,
    /// Every weapon's keyframe entries, 10 a weapon, in the infos' order.
    pub weapon_keyframes: Vec<AttackKeyframes>,
    /// The angle of one of `n` sectors of a turn, by `n` (4096 for 0 and 1): a gun's rays turn by them.
    pub sector_angles: Vec<i16>,
    /// Where a dying character's blood pools go, by the animation it dies in.
    pub blood_pools: BloodPools,
}

/// A dying character's blood pools: animation `a`'s spots are entries `starts[a]` up to `starts[a + 1]` of `spots`; each spot a
/// random distance ahead (its range, then the least) and one to the side (range, least), 4096ths; each animation's pools' size,
/// up to a quarter more at random.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BloodPools {
    pub starts: Vec<i16>,
    pub spots: Vec<[i16; 4]>,
    pub sizes: Vec<u8>,
}

/// What a weapon uses: its sounds (the attack's, the reload's and an empty weapon's; 0 none), its animations (lowering
/// it, the attack, the attack held), the reload's sound keyframe, and its keyframe entries (the high four bits: the
/// attack's; the low four: the lowering's).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WeaponInfo {
    pub attack_sound: i16,
    pub reload_sound: i16,
    pub empty_sound: i16,
    pub anim_stop_aiming: u8,
    pub anim_attack: u8,
    pub anim_attack_hold: u8,
    pub reload_keyframe: u8,
    pub entries: u8,
}

/// A weapon's keyframe entry: the keyframes between which an aiming animation lets an attack start (first, last), and
/// four bytes the game never reads (kept as the disc has them).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AttackKeyframes {
    pub unread: [u8; 4],
    pub first: i16,
    pub last: i16,
}

/// Harry's tables by keyframe: while falling forward and backward, his box's top and its offset by the keyframe past
/// each fall's first (rows of top, offset); the kick's and the stomp's reach by keyframe; how far his cylinder slides
/// while dying and while pinned, by the keyframe past the special animation's start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HarryKeyframes {
    pub fall_forward_box: Vec<(i16, i16)>,
    pub fall_backward_box: Vec<(i16, i16)>,
    pub kick_reach: Vec<i16>,
    pub stomp_reach: Vec<i16>,
    pub dying_shift: Vec<i16>,
    pub pinned_shift: Vec<i16>,
}

/// An attack kind: its reach and its near reach (4096ths of a metre), its damage, a blow's least box size on each axis
/// (x, y, z; 4096ths of a metre), a gun's time between shots (4096ths of a keyframe; 0 one shot), the shots it fires,
/// the rays each shot fires, its spread and its sectors, how hard a hit pushes (4096ths), its hit window's start and
/// length (keyframes), how it hurts (3 a gun's shots, 1 a blow that goes on after it hits, any other a blow that ends
/// when it hits), the hurt sound it picks and its sound group. A kind is a blow or a gun, and the disc keeps a blow's
/// sizes where a gun keeps its interval and counts; the converter gives each meaning its own value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AttackKind {
    pub reach: u16,
    pub near_reach: i16,
    pub damage: u16,
    pub least_size: [u16; 3],
    pub shot_interval: u16,
    pub shots: u8,
    pub rays_per_shot: u8,
    pub spread: u8,
    pub sectors: u8,
    pub push: u16,
    pub hit_start: u8,
    pub hit_length: u8,
    pub hurt_kind: u8,
    pub hurt_sound: u8,
    pub sound_group: u8,
}

impl Tables3d {
    /// The record's name.
    pub const NAME: &'static str = "tables3d";

    /// Reads the record from the converted data folder.
    pub fn read(data: &Path) -> std::io::Result<Tables3d> {
        read_record(data, Self::NAME)
    }
}

/// The camera's constants.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CameraTables {
    /// The automatic camera's movement.
    pub auto_move: Movement,
    /// The automatic camera's turning, and the turning while looking from the subject's eyes.
    pub auto_turn: Turning,
    pub self_view_turn: Turning,
    /// The radius kept clear in front of the subject by the angle to it: 9 points over half a turn, 4096ths of the
    /// base radius.
    pub clear_radii: [i32; 9],
    /// A settling road's base pitch by the pitch it looks at: 5 points over a quarter turn.
    pub settle_pitches: [i32; 5],
    /// The one road the camera takes on a map with no roads.
    pub no_roads: CameraRoad,
    /// The near road chosen when no road is near; its road is the no-roads road.
    pub no_near_road: NoNearRoad,
}

/// The near road chosen when no road is near, as the file holds it: the axis its road runs along (0 z, 1 x), its
/// priority, the subject's distance from its switch box and the way back in (x and z), and its road box and switch box.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoNearRoad {
    pub axis: u8,
    pub priority: u8,
    pub distance: i32,
    pub back_x: i32,
    pub back_z: i32,
    pub area: RoadArea,
    pub switch_area: RoadArea,
}

/// How the camera moves: acceleration and top speed, across the ground and up and down (4096ths of a metre).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Movement {
    pub accel_xz: i32,
    pub accel_y: i32,
    pub max_speed_xz: i32,
    pub max_speed_y: i32,
}

/// How the camera turns to look: turning acceleration and top turning speed, pitch and yaw.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Turning {
    pub accel_x: i32,
    pub accel_y: i32,
    pub max_speed_x: i16,
    pub max_speed_y: i16,
}

/// The light's and the fog's tables.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LightTables {
    pub presets: Vec<Preset>,
    /// The preset pairs (flashlight off, on) a map kind picks from.
    pub preset_pairs: Vec<PresetPair>,
    /// The view distance by the spotlight's strength without fog.
    pub spot_distances: [i32; 5],
    /// The light's fall-off shape.
    pub falloff_shape: [i32; 3],
    /// The fog ramp's curve over the near distance.
    pub fog_curve: [i32; 17],
}

/// A light preset: its flags (dark, the flashlight allowed, the brightness on, the lighter, the lens flare on), how
/// dark, the light's kind (0 none, 1 a point light, 2 a spotlight), the spotlight's and the world light's strength and
/// the world's tint (4096ths), the fog's mode (0, 1, 3 its distance; 2 none) and distance (4096ths of a metre), the
/// fog's colour, whether the light's and the world's tints overlap and their colours, the particles' two colours.
/// A colour is red, green, blue.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preset {
    pub flags: u8,
    pub darkness: u8,
    pub light_kind: u8,
    pub spotlight: i16,
    pub world_light: i16,
    pub world_tint: [i16; 3],
    pub fog_mode: u8,
    pub fog_distance: i32,
    pub fog_colour: [u8; 3],
    pub tint_overlap: u8,
    pub light_tint: [u8; 3],
    pub tint: [u8; 3],
    pub particle_colours: [[u8; 3]; 2],
}

/// A map kind's two presets: with the flashlight off and on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PresetPair {
    pub off: u8,
    pub on: u8,
}

/// A character kind: the files of its animations, its model and its texture (file numbers; -1 none), its model's draw
/// scale (256ths) and blend mode, what the camera's look height is measured from (0 the character, 1 the ground under
/// it, 2 the camera's look height) and its offset (256ths of a metre), and the points its screen bounds grow by (each
/// on a bone; none for most kinds).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CharacterKind {
    pub animation_file: i16,
    pub model_file: i16,
    pub texture_file: i16,
    pub scale: u16,
    pub blend: u8,
    pub camera_anchor: u8,
    pub camera_offset_y: i16,
    pub bound_points: Vec<BoundPoint>,
}

/// A point on a bone (whole units in the bone's space).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BoundPoint {
    pub x: i16,
    pub y: i16,
    pub z: i16,
    pub bone: i16,
}

/// The glows' shapes: the quads every glow is made of, the kinds of glow (each a run of the quads), and the normals a
/// lit glow's corners are coloured by (top, left, right, bottom).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GlowTables {
    pub quads: Vec<GlowQuad>,
    pub kinds: Vec<GlowKind>,
    pub normals: Vec<GlowNormal>,
}

/// A glow's quad: its rise above the glow's point, its distance and angle around it (4096ths of a turn), its half width
/// and its height (whole units).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GlowQuad {
    pub rise: i16,
    pub distance: i16,
    pub angle: i16,
    pub half_width: i16,
    pub height: i16,
}

/// A kind of glow: its quads (`count` of them from `first_quad`), the rise its light is taken at, and its texels'
/// left, top, right and bottom in the glow's picture.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GlowKind {
    pub first_quad: u8,
    pub count: u8,
    pub light_rise: i16,
    pub left: u8,
    pub top: u8,
    pub right: u8,
    pub bottom: u8,
}

/// A normal (4096ths).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GlowNormal {
    pub x: i16,
    pub y: i16,
    pub z: i16,
}

impl Named for Tables3d {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.camera.visit_field("camera", v);
        self.light.visit_field("light", v);
        self.characters.visit_field("characters", v);
        self.glows.visit_field("glows", v);
        self.harry_anims.visit_field("harry_anims", v);
        self.harry_keyframes.visit_field("harry_keyframes", v);
        self.attack_kinds.visit_field("attack_kinds", v);
        self.weapon_infos.visit_field("weapon_infos", v);
        self.weapon_anims.visit_field("weapon_anims", v);
        self.weapon_keyframes.visit_field("weapon_keyframes", v);
        numbers(&mut self.sector_angles, "sector_angles", v);
        self.blood_pools.visit_field("blood_pools", v);
    }
}

impl Named for BloodPools {
    fn visit(&mut self, v: &mut dyn Visitor) {
        numbers(&mut self.starts, "starts", v);
        self.spots.visit_field("spots", v);
        self.sizes.visit_field("sizes", v);
    }
}

impl Named for WeaponInfo {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.attack_sound.visit_field("attack_sound", v);
        self.reload_sound.visit_field("reload_sound", v);
        self.empty_sound.visit_field("empty_sound", v);
        self.anim_stop_aiming.visit_field("anim_stop_aiming", v);
        self.anim_attack.visit_field("anim_attack", v);
        self.anim_attack_hold.visit_field("anim_attack_hold", v);
        self.reload_keyframe.visit_field("reload_keyframe", v);
        self.entries.visit_field("entries", v);
    }
}

impl Named for AttackKeyframes {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.unread.visit_field("unread", v);
        self.first.visit_field("first", v);
        self.last.visit_field("last", v);
    }
}

/// A list of numbers under its name: its length, then each number under the list's name.
fn numbers(list: &mut Vec<i16>, name: &str, v: &mut dyn Visitor) {
    let mut len = list.len();
    v.list(name, &mut len);
    list.resize(len, 0);
    for n in list.iter_mut() {
        n.visit_field(name, v);
    }
}

/// A list of rows (top, offset) under its name: its length, then each row entered under the list's name.
fn rows(list: &mut Vec<(i16, i16)>, name: &str, v: &mut dyn Visitor) {
    let mut len = list.len();
    v.list(name, &mut len);
    list.resize(len, (0, 0));
    for (top, offset) in list.iter_mut() {
        v.enter(name);
        top.visit_field("top", v);
        offset.visit_field("offset", v);
        v.leave();
    }
}

impl Named for HarryKeyframes {
    fn visit(&mut self, v: &mut dyn Visitor) {
        rows(&mut self.fall_forward_box, "fall_forward_box", v);
        rows(&mut self.fall_backward_box, "fall_backward_box", v);
        numbers(&mut self.kick_reach, "kick_reach", v);
        numbers(&mut self.stomp_reach, "stomp_reach", v);
        numbers(&mut self.dying_shift, "dying_shift", v);
        numbers(&mut self.pinned_shift, "pinned_shift", v);
    }
}

impl Named for AttackKind {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.reach.visit_field("reach", v);
        self.near_reach.visit_field("near_reach", v);
        self.damage.visit_field("damage", v);
        self.least_size.visit_field("least_size", v);
        self.shot_interval.visit_field("shot_interval", v);
        self.shots.visit_field("shots", v);
        self.rays_per_shot.visit_field("rays_per_shot", v);
        self.spread.visit_field("spread", v);
        self.sectors.visit_field("sectors", v);
        self.push.visit_field("push", v);
        self.hit_start.visit_field("hit_start", v);
        self.hit_length.visit_field("hit_length", v);
        self.hurt_kind.visit_field("hurt_kind", v);
        self.hurt_sound.visit_field("hurt_sound", v);
        self.sound_group.visit_field("sound_group", v);
    }
}

impl Named for GlowTables {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.quads.visit_field("quads", v);
        self.kinds.visit_field("kinds", v);
        self.normals.visit_field("normals", v);
    }
}

impl Named for GlowQuad {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.rise.visit_field("rise", v);
        self.distance.visit_field("distance", v);
        self.angle.visit_field("angle", v);
        self.half_width.visit_field("half_width", v);
        self.height.visit_field("height", v);
    }
}

impl Named for GlowKind {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.first_quad.visit_field("first_quad", v);
        self.count.visit_field("count", v);
        self.light_rise.visit_field("light_rise", v);
        self.left.visit_field("left", v);
        self.top.visit_field("top", v);
        self.right.visit_field("right", v);
        self.bottom.visit_field("bottom", v);
    }
}

impl Named for GlowNormal {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.x.visit_field("x", v);
        self.y.visit_field("y", v);
        self.z.visit_field("z", v);
    }
}

impl Record for Tables3d {
    const KIND: &'static str = "tables3d";
}

impl Named for CameraTables {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.auto_move.visit_field("auto_move", v);
        self.auto_turn.visit_field("auto_turn", v);
        self.self_view_turn.visit_field("self_view_turn", v);
        self.clear_radii.visit_field("clear_radii", v);
        self.settle_pitches.visit_field("settle_pitches", v);
        self.no_roads.visit_field("no_roads", v);
        self.no_near_road.visit_field("no_near_road", v);
    }
}

impl Named for NoNearRoad {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.axis.visit_field("axis", v);
        self.priority.visit_field("priority", v);
        self.distance.visit_field("distance", v);
        self.back_x.visit_field("back_x", v);
        self.back_z.visit_field("back_z", v);
        self.area.visit_field("area", v);
        self.switch_area.visit_field("switch_area", v);
    }
}

impl Named for Movement {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.accel_xz.visit_field("accel_xz", v);
        self.accel_y.visit_field("accel_y", v);
        self.max_speed_xz.visit_field("max_speed_xz", v);
        self.max_speed_y.visit_field("max_speed_y", v);
    }
}

impl Named for Turning {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.accel_x.visit_field("accel_x", v);
        self.accel_y.visit_field("accel_y", v);
        self.max_speed_x.visit_field("max_speed_x", v);
        self.max_speed_y.visit_field("max_speed_y", v);
    }
}

impl Named for LightTables {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.presets.visit_field("presets", v);
        self.preset_pairs.visit_field("preset_pairs", v);
        self.spot_distances.visit_field("spot_distances", v);
        self.falloff_shape.visit_field("falloff_shape", v);
        self.fog_curve.visit_field("fog_curve", v);
    }
}

impl Named for Preset {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.flags.visit_field("flags", v);
        self.darkness.visit_field("darkness", v);
        self.light_kind.visit_field("light_kind", v);
        self.spotlight.visit_field("spotlight", v);
        self.world_light.visit_field("world_light", v);
        self.world_tint.visit_field("world_tint", v);
        self.fog_mode.visit_field("fog_mode", v);
        self.fog_distance.visit_field("fog_distance", v);
        self.fog_colour.visit_field("fog_colour", v);
        self.tint_overlap.visit_field("tint_overlap", v);
        self.light_tint.visit_field("light_tint", v);
        self.tint.visit_field("tint", v);
        self.particle_colours.visit_field("particle_colours", v);
    }
}

impl Named for PresetPair {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.off.visit_field("off", v);
        self.on.visit_field("on", v);
    }
}

impl Named for CharacterKind {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.animation_file.visit_field("animation_file", v);
        self.model_file.visit_field("model_file", v);
        self.texture_file.visit_field("texture_file", v);
        self.scale.visit_field("scale", v);
        self.blend.visit_field("blend", v);
        self.camera_anchor.visit_field("camera_anchor", v);
        self.camera_offset_y.visit_field("camera_offset_y", v);
        self.bound_points.visit_field("bound_points", v);
    }
}

impl Named for BoundPoint {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.x.visit_field("x", v);
        self.y.visit_field("y", v);
        self.z.visit_field("z", v);
        self.bone.visit_field("bone", v);
    }
}
