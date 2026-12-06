// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The camera that follows Harry along the map's camera roads (decisions FEEL, CAMIN, MOVE), and what the game asks of
//! it (a point to look at, a point to move to, back to following).
//!
//! The camera reads no other system's state: its start takes the map's roads, the camera tables, Harry's position and
//! the session's switches; its frame takes a `Subject` (what it follows), the `Sighted` characters and the frame's
//! inputs (`Inputs`). Each frame it
//! - takes in the subject (`follow`'s part: its bottom, top and middle, the look-ahead switch),
//! - finds the roads near the subject and picks the one it keeps to, with the nearest enemy (`roads`, `frame`),
//! - moves its target point toward the ideal place on that road and itself toward the target (`position`),
//! - sets where it looks (`look`) and turns toward it, keeping the subject in the picture (`orientation`),
//! - and leaves the system the view is drawn from in `view` (with the projection distance `projection`).
//!
//! Units are the game's: positions 4096 to a metre (Y down), angles 4096 to a turn, a road's boxes 16 to a metre. Every
//! value, branch and order is the game's; only where the inputs come from is ours.

pub mod follow;
mod frame;
mod look;
mod orientation;
mod position;
mod roads;

use engine::draw2d::Screen;

use crate::GameData;
use crate::maths::{self, Transform, Vector};
use crate::records::maps::{CameraRoad, RoadArea};
use crate::records::tables3d::{CameraTables, Movement, NoNearRoad, Turning};

pub use follow::{follow_harry, follow_harry_entering, hand_over, start_harry_in_map, warp_behind_harry};

/// Three angles (x pitch, y yaw, z roll), each held to the game's 16 bits.
pub type Angles = [i16; 3];

/// A placement the game makes step after step, warping the camera each time (the Efficient app's camera cuts, Nov 28):
/// a cutscene's track (its shot), the subject's eyes, or a place's camera that goes along with what it shows. Its next
/// step is no jump: the hand-over blends it like any other step and cuts only where the view really jumps (a new shot,
/// the placement's first step, any other warp). The game's state never reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Along {
    /// Along a cutscene's track: which track (its origin, its shots and its camera's keyframes: tracks differ in them),
    /// the shot (segment) its time is in (none past its shots) and the time (4096 to a keyframe).
    Track { origin: [i32; 3], shots: usize, keys: usize, shot: Option<usize>, time: i32 },
    /// From the subject's eyes (`mode::SELF_VIEW`).
    Eyes,
    /// A place's own camera that goes along with what it shows every step (the name says which).
    Goes(&'static str),
}

impl Along {
    /// The placement along `track` at `time`.
    pub fn track(track: &crate::records::anims::Cutscene, time: i32) -> Along {
        Along::Track {
            origin: track.origin,
            shots: track.segments.len(),
            keys: track.camera.keyframes.len(),
            shot: crate::anim::cutscene::shot_at(time, &track.segments),
            time,
        }
    }

    /// Whether this step's placement goes on from `before`, last step's, the step `dt` long (4096ths of a second): the
    /// same track in the same shot (`anim::cutscene::new_shot`'s rule: the drawing cuts at a new shot), its time neither
    /// gone back nor on faster than a keyframe a 60th of a second (a scene plays its track at its rate, 40 keyframes a
    /// second at the most; a timer set, as a scene's timer jumps to a part's start, puts the camera elsewhere even a
    /// keyframe on); the eyes again; the same place's camera again.
    pub fn goes_on_from(&self, before: &Along, dt: i32) -> bool {
        match (self, before) {
            (
                Along::Track { origin, shots, keys, shot: Some(shot), time },
                Along::Track { origin: o, shots: s, keys: k, shot: Some(was), time: then },
            ) => origin == o && shots == s && keys == k && shot == was && (0..=dt.wrapping_mul(60)).contains(&(time - then)),
            (Along::Eyes, Along::Eyes) => true,
            (Along::Goes(a), Along::Goes(b)) => a == b,
            _ => false,
        }
    }
}

/// The session's camera-rail switch: the camera's start reads it and clears it (`SESSION_CAMERA_RAIL`'s value).
const CAMERA_RAIL: u32 = 64;

/// The camera's flags.
pub mod flag {
    /// The game moves the camera to a point, or makes it look at one.
    pub const USER_MOVE: u32 = 1;
    pub const USER_LOOK: u32 = 2;
    /// Straight there this frame: the camera, the look, the target point.
    pub const WARP_CAMERA: u32 = 4;
    pub const WARP_LOOK: u32 = 8;
    pub const WARP_TARGET: u32 = 16;
    pub const WARP_ALL: u32 = WARP_CAMERA | WARP_LOOK | WARP_TARGET;
    /// Keep the subject in the picture.
    pub const SUBJECT_IN_VIEW: u32 = 128;
    /// No looking ahead.
    pub const NO_LOOK_AHEAD: u32 = 256;
    /// The view button is held, and was last frame.
    pub const VIEW_HELD: u32 = 512;
    pub const VIEW_WAS_HELD: u32 = 1024;
}

/// How the camera moves: following the subject, settling where it is, at a road's fixed angle, from the subject's
/// eyes, along the rail through a door.
pub mod mode {
    pub const CHASE: u32 = 0;
    pub const SETTLE: u32 = 1;
    pub const FIXED_ANGLE: u32 = 2;
    pub const SELF_VIEW: u32 = 3;
    pub const THROUGH_DOOR: u32 = 4;
}

/// A road's flags.
pub mod road_flag {
    /// Warp the camera coming onto the road, or leaving it.
    pub const WARP_IN: u8 = 2;
    pub const WARP_OUT: u8 = 4;
    /// Don't swing the camera out of the way in front of the subject.
    pub const NO_FRONT_FLIP: u8 = 8;
    /// Don't look up too far when looking ahead.
    pub const LIMIT_LOOK_UP: u8 = 16;
    /// Used only with no enemy near, only with one.
    pub const NO_ENEMY: u8 = 32;
    pub const NEAR_ENEMY: u8 = 64;
    /// Merges with the roads of its kind next to it.
    pub const MERGE: u8 = 128;
}

/// A road's kinds.
pub mod road_kind {
    pub const ROAD: u8 = 0;
    pub const EFFECT: u8 = 1;
    pub const EVENT: u8 = 2;
}

/// How big a road's place is.
pub mod size {
    pub const TINY: u8 = 0;
    pub const SMALL: u8 = 1;
    pub const WIDE: u8 = 2;
}

/// Which list a road is in: the map's roads, or the one road the camera takes on a map with none (the no-near road's
/// road is that one).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RoadList {
    #[default]
    NoRoads,
    Map,
}

/// A road by its list and its place there; two roads are the same road when their references are equal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoadRef {
    pub list: RoadList,
    pub place: usize,
}

/// A road near the subject: the road, which axis it runs along (0 z, 1 x), its priority, how far the subject is from
/// its switch box (negative inside) and the way back in (x and z), and its two boxes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NearRoad {
    pub road: RoadRef,
    pub axis: u8,
    pub priority: u8,
    pub distance: i32,
    pub back_x: i32,
    pub back_z: i32,
    pub area: RoadArea,
    pub switch_area: RoadArea,
}

impl NearRoad {
    /// The no-near road as the tables hold it, its road the no-roads road.
    fn none(n: &NoNearRoad) -> NearRoad {
        NearRoad {
            road: RoadRef { list: RoadList::NoRoads, place: 0 },
            axis: n.axis,
            priority: n.priority,
            distance: n.distance,
            back_x: n.back_x,
            back_z: n.back_z,
            area: n.area,
            switch_area: n.switch_area,
        }
    }
}

/// A box's bounds in world units (4096 to a metre): min x, max x, min z, max z.
fn bounds(a: &RoadArea) -> (i32, i32, i32, i32) {
    let w = |v: i16| (v as i32) << 8;
    (w(a.min_x), w(a.max_x), w(a.min_z), w(a.max_z))
}

/// The through-door camera: on, the time on, the rail's heading and start, the subject's distance from the start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ThroughDoor {
    pub active: bool,
    pub timer: i32,
    pub rail_heading: i16,
    pub rail_start: Vector,
    pub distance: i32,
}

/// What the camera follows this frame, as the follow reads it from Harry: his position, move speed, heading, turning
/// speed and facing, his head point and the ground under him; with them his head bone's world system and what he is
/// doing (his animation's status), which the look from his eyes reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Subject {
    pub position: Vector,
    pub move_speed: i32,
    pub heading: i32,
    pub turn_speed: i16,
    pub facing: i16,
    pub head: Vector,
    pub ground: i32,
    pub head_bone: Transform,
    pub anim_status: i32,
}

/// A character the camera may see: its id, model kind (0: none there), health, whether it is hidden or holding still,
/// where it is (its own height included), its death time (counted by the camera and handed back) and whether Harry
/// targets it while he aims.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sighted {
    pub id: i32,
    pub kind: i32,
    pub health: i32,
    pub hidden: bool,
    pub still: bool,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub death_time: u16,
    pub aimed_at: bool,
}

/// The frame's other inputs: enemies ignored (the session's switch 32), the frame's time step, the view button held,
/// the reversed-view option, the from-the-eyes option, the screen's size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inputs {
    pub enemies_ignored: bool,
    pub delta_time: i32,
    pub view_held: bool,
    pub view_reversed: bool,
    pub self_view: bool,
    pub screen: Screen,
}

/// The camera's whole state.
#[derive(Clone, Debug, Default)]
pub struct Camera {
    /// Whether the camera runs.
    pub active: bool,
    /// Its copy of the running map's roads (the no-roads road alone on a map with none) and which list that is.
    roads: Vec<CameraRoad>,
    roads_list: RoadList,
    /// The camera tables, copied at its start.
    tables: CameraTables,
    /// The running map's kind.
    map_kind: i32,
    pub flags: u32,
    /// Start the through-door camera at the next frame; the through-door camera.
    start_through_door: bool,
    pub through_door: ThroughDoor,
    /// Half the picture's angle, up and across.
    half_view_y: i16,
    half_view_x: i16,
    /// The projection distance.
    pub projection: i16,
    /// How the camera moves to a point the game set.
    user_move: Movement,
    /// The point the camera moves toward; where it is; the heading it moves along; its velocity (4.12 a second).
    pub target: Vector,
    pub position: Vector,
    pub heading: i16,
    pub velocity: Vector,
    /// The radius kept clear in front of the subject last frame, -1 none.
    clear_radius: i32,
    /// How the camera turns to look at a point the game set.
    user_turn: Turning,
    /// The point to look at, its lowest height (Y down) and the roll to look with.
    pub look_target: Vector,
    look_max_y: i32,
    look_roll: i16,
    /// The camera's angles and its system this frame.
    pub angles: Angles,
    pub matrix: Transform,
    /// The look's angles against the base angles, and their turning speed; the base angles (zero but on a settling
    /// road).
    offset_angles: Angles,
    offset_speed: Angles,
    base_angles: Angles,
    /// Look from Harry's head at the next frame; use `look_at_matrix` at the next frame.
    look_from_head: bool,
    look_at_matrix: Transform,
    use_look_at_matrix: bool,
    /// The heading from the subject to the ideal camera place.
    ideal_heading: i16,
    /// The target point's velocity, heading and speed on the ground.
    target_velocity: Vector,
    target_heading: i16,
    target_speed: i32,
    /// The subject: where it is, its bottom, top, middle and ground heights, its head, its speed, heading and turning
    /// speed, which way it faces, how wide it looks, its radius.
    subject: Vector,
    subject_bottom: i32,
    subject_top: i32,
    subject_middle: i32,
    subject_ground: i32,
    subject_head: Vector,
    subject_speed: i32,
    subject_heading: i16,
    subject_turn_speed: i16,
    subject_facing: i16,
    subject_facing_width: i16,
    subject_radius: i32,
    /// The roads near the subject this frame.
    near_roads: Vec<NearRoad>,
    /// The road the camera is on, a copy of a near road.
    pub current: NearRoad,
    /// The nearest enemy (its id) and its distance on the ground.
    pub nearest_enemy: Option<i32>,
    pub nearest_enemy_distance: i32,
    /// A height events set for enemies whose look is anchored on it.
    look_y: i32,
    /// This frame's blend of the automatic and the eyes' turning.
    blended_turn: Turning,
    /// The time the camera has looked from the eyes, for its shake.
    self_view_time: i32,
    /// Whether the camera moved smoothly last frame (`mode::SETTLE`) or jumped (`mode::CHASE`).
    pub smooth: u32,
    /// How much the camera looks down on the subject (4.12; above 0, no looking ahead).
    pub elevation: i16,
    /// The heading, roll, distance and height its start and the debug cameras keep.
    pub orbit_heading: i16,
    pub orbit_roll: i16,
    pub orbit_distance: i32,
    pub orbit_height: i32,
    /// The system the view is drawn from this frame (its rotation 4.12, its move 256 to a metre).
    pub view: Transform,
    /// The camera or its look jumped in its last frame (a warp that is not a placement going on: `Along`): the
    /// hand-over cuts there.
    pub cut: bool,
    /// This frame's placement going on step after step, if its warp was the last one this frame.
    along: Option<Along>,
    /// Last frame's, if it warped.
    along_before: Option<Along>,
    /// This frame warped the camera or its look as a jump (a new placement).
    jumped: bool,
    /// Last frame's camera as it handed over: its place, the point its look was warped to (if it was), its projection.
    before: (Vector, Option<Vector>, i16),
    /// What the view was drawn from this frame and last frame (`frame::hand_to_view`).
    view_from: [ViewFrom; 2],
}

/// What a frame's view is drawn from (`orientation::hand_to_view`): the camera's own system, an orbit of the subject's
/// head, or a system the game set (a bone's).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ViewFrom {
    #[default]
    Own,
    Head,
    Set,
}

impl Camera {
    /// The road at `r`.
    fn road(&self, r: RoadRef) -> &CameraRoad {
        match r.list {
            RoadList::NoRoads => &self.tables.no_roads,
            RoadList::Map => &self.roads[r.place],
        }
    }

    /// The road the camera is on.
    fn current_road(&self) -> &CameraRoad {
        self.road(self.current.road)
    }

    /// Starts the camera in a map: smooth, level; behind Harry at `harry` facing the orbit's heading, warped there
    /// (starting the through-door camera if the session's camera rail asks, then cleared); on the map's `roads` (the
    /// no-roads road on a map with none); turned on with the screen's projection (`screen_height`); the orbit reset
    /// (3 metres, level). `map_kind` is the map's kind.
    #[allow(clippy::too_many_arguments)]
    pub fn start_in_map(
        &mut self,
        data: &GameData,
        roads: &[CameraRoad],
        map_kind: i32,
        tables: &CameraTables,
        harry: Vector,
        session_flags: &mut u32,
        screen_height: i32,
    ) {
        self.tables = tables.clone();
        self.map_kind = map_kind;
        self.smooth = mode::CHASE;
        self.elevation = 0;
        self.warp_behind(data, harry, session_flags);
        self.init(roads);
        self.start(screen_height);
        self.orbit_roll = 0;
        self.orbit_distance = 12288;
        self.orbit_height = 0;
    }

    /// Puts the camera 1.5 metres behind `pos` facing the orbit's heading and 1.7 metres up, warped there, starting the
    /// through-door camera if the session's camera rail is on (then cleared).
    pub fn warp_behind(&mut self, data: &GameData, pos: Vector, session_flags: &mut u32) {
        let heading = self.orbit_heading as i32;
        let place = [
            pos[0].wrapping_sub(maths::sin(data, heading).wrapping_mul(6144) >> 12),
            pos[1].wrapping_sub(6963),
            pos[2].wrapping_sub(maths::cos(data, heading).wrapping_mul(6144) >> 12),
        ];
        self.set_first_place(place, self.orbit_heading, *session_flags & CAMERA_RAIL != 0);
        *session_flags &= !CAMERA_RAIL;
    }

    /// Sets the camera up for a map: off, on `roads` (none: the no-roads road), on no road, no radius kept clear, the
    /// look no lower than 30 metres below the origin, nothing pending.
    fn init(&mut self, roads: &[CameraRoad]) {
        self.active = false;
        if roads.is_empty() {
            self.roads = vec![self.tables.no_roads.clone()];
            self.roads_list = RoadList::NoRoads;
        } else {
            self.roads = roads.to_vec();
            self.roads_list = RoadList::Map;
        }
        self.current = NearRoad::none(&self.tables.no_near_road);
        self.clear_radius = -1;
        self.look_max_y = 30 * 4096;
        self.look_from_head = false;
        self.use_look_at_matrix = false;
    }

    /// Turns the camera on, with the screen's projection.
    fn start(&mut self, screen_height: i32) {
        self.active = true;
        self.look_from_head = false;
        self.use_look_at_matrix = false;
        self.projection = screen_height as i16;
    }

    /// The camera's first place: at `pos`, still, its target there too, everything warped; the ideal place behind the
    /// subject facing `facing`; on no road; the through-door camera off, to start at the next frame if `through_door`.
    fn set_first_place(&mut self, pos: Vector, facing: i16, through_door: bool) {
        self.offset_speed = [0; 3];
        self.flags = flag::WARP_ALL;
        self.jumped();
        self.position = pos;
        self.heading = 0;
        self.velocity = [0; 3];
        self.target = pos;
        self.target_velocity = [0; 3];
        self.target_speed = 0;
        self.ideal_heading = maths::wrap(facing as i32 + 2048) as i16;
        self.current = NearRoad::none(&self.tables.no_near_road);
        self.start_through_door = through_door;
        self.set_through_door(frame::ThroughDoorCommand::End, 0);
    }

    /// Sets the `on` flags and clears the `off` ones.
    pub fn set_flags(&mut self, on: u32, off: u32) {
        self.flags = (self.flags | on) & !off;
    }

    /// The lens flare of the camera's road.
    pub fn lens_flare(&self) -> i32 {
        self.current_road().lens_flare as i32
    }

    /// Makes the camera look at `target`, turning as `params` say (none: the automatic camera's), straight there if
    /// `warp`; the subject need not stay in the picture.
    pub fn look_at(&mut self, target: Vector, params: Option<&Turning>, warp: bool) {
        self.set_look(target, params, warp);
        if warp {
            self.jumped();
        }
    }

    /// Moves the camera to `target`, as `params` say (none: the automatic camera's), straight there if `warp`.
    pub fn move_to(&mut self, target: Vector, params: Option<&Movement>, warp: bool) {
        self.set_move(target, params, warp);
        if warp {
            self.jumped();
        }
    }

    /// `move_to` warped (`params` as there), as the next step of a placement going on (`along`): the same move for
    /// the game; for the hand-over no jump where it goes on from last frame's.
    pub fn move_along(&mut self, target: Vector, params: Option<&Movement>, along: Along) {
        self.set_move(target, params, true);
        self.along = Some(along);
    }

    /// `look_at` warped (`params` as there), as the next step of a placement going on (`along`).
    pub fn look_along(&mut self, target: Vector, params: Option<&Turning>, along: Along) {
        self.set_look(target, params, true);
        self.along = Some(along);
    }

    /// A warp this frame that jumps: a new placement (the hand-over cuts), ending any placement going on before it.
    fn jumped(&mut self) {
        self.jumped = true;
        self.along = None;
    }

    fn set_look(&mut self, target: Vector, params: Option<&Turning>, warp: bool) {
        self.flags = self.flags & !(flag::USER_LOOK | flag::SUBJECT_IN_VIEW) | flag::USER_LOOK;
        if warp {
            self.flags |= flag::WARP_LOOK;
        }
        self.look_target = target;
        self.look_roll = 0;
        self.user_turn = params.unwrap_or(&self.tables.auto_turn).clone();
    }

    fn set_move(&mut self, target: Vector, params: Option<&Movement>, warp: bool) {
        self.flags = self.flags & !(flag::USER_MOVE | flag::WARP_CAMERA) | flag::USER_MOVE;
        if warp {
            self.flags |= flag::WARP_CAMERA;
        }
        self.target = target;
        self.user_move = params.unwrap_or(&self.tables.auto_move).clone();
    }

    /// The automatic camera's movement and turning (the game's own moves start from them).
    pub fn auto_params(&self) -> (&Movement, &Turning) {
        (&self.tables.auto_move, &self.tables.auto_turn)
    }

    /// Sets the projection distance.
    pub fn set_projection(&mut self, distance: i16) {
        self.projection = distance;
    }

    /// Back to the automatic camera (warped there if `warp`), with the screen's projection (`screen_height`).
    pub fn back_to_auto(&mut self, warp: bool, screen_height: i32) {
        if warp {
            self.flags |= flag::WARP_ALL;
            self.jumped();
        }
        self.flags &= !(flag::USER_MOVE | flag::USER_LOOK);
        self.projection = screen_height as i16;
    }

    /// The height events set for the look.
    pub fn look_y(&self) -> i32 {
        self.look_y
    }

    pub fn set_look_y(&mut self, y: i32) {
        self.look_y = y;
    }

    /// Look from Harry's head at the next frame.
    pub fn look_from_head_next(&mut self) {
        self.look_from_head = true;
    }

    /// Gives the view a system at the next frame instead of the camera's: the bone's world system `bone` turned by
    /// `turn` (the Z-X-Y rotation turned back), at `pos`.
    pub fn look_from_bone(&mut self, data: &GameData, bone: &Transform, turn: Vector, pos: Vector) {
        self.use_look_at_matrix = true;
        let rotation = maths::rotation(data, turn, maths::Order::ZxyInverse);
        self.look_at_matrix =
            Transform { rotation: maths::mul(&bone.rotation, &rotation), translation: pos.map(|c| c >> 4) };
    }

    /// Whether the camera moved smoothly last frame (`mode::SETTLE`) or jumped (`mode::CHASE`).
    pub fn moved_smoothly(&self) -> u32 {
        self.smooth
    }

    /// How much the camera looks down on the subject (4.12; above 0, no looking ahead).
    pub fn set_elevation(&mut self, rate: i16) {
        self.elevation = rate;
    }

    /// The camera's frame: the follow's part (the subject's bottom raised by the elevation, its top 1.7 metres up,
    /// no looking ahead while the elevation is above 0), then the camera's run; whether it moved smoothly kept. Each
    /// sighted character's death time is counted and handed back. `ground` gives the ground's kind and height at an
    /// x and z (as physics' ground query gives them); it is asked once, only for the nearest enemy whose kind anchors
    /// the camera on the ground, where the look ahead reads it (a ground query moves the collision's kept state).
    pub fn frame(
        &mut self,
        data: &GameData,
        subject: &Subject,
        sighted: &mut [Sighted],
        inputs: &Inputs,
        ground: &mut dyn FnMut(i32, i32) -> (i8, i32),
    ) {
        let pos = subject.position;
        let top = pos[1].wrapping_add(-6963);
        let bottom = pos[1].wrapping_add((self.elevation as i32 * -2048) >> 12);
        if self.elevation > 0 {
            self.set_flags(flag::NO_LOOK_AHEAD, 0);
        } else {
            self.set_flags(0, flag::NO_LOOK_AHEAD);
        }
        self.set_subject(subject, bottom, top);
        self.cut = false;
        self.smooth = self.run(data, subject, sighted, inputs, ground) as u32;
    }

    /// Takes in the subject this frame: where it is, its bottom and top (the middle between them), the ground, its
    /// head, its speed, heading and turning speed, which way it faces, how wide it looks (1365) and its radius (11
    /// metres).
    fn set_subject(&mut self, s: &Subject, bottom: i32, top: i32) {
        self.subject = s.position;
        self.subject_bottom = bottom;
        self.subject_top = top;
        self.subject_middle = bottom.wrapping_add(top) >> 1;
        self.subject_ground = s.ground;
        self.subject_head = s.head;
        self.subject_speed = s.move_speed as i16 as i32;
        self.subject_facing = s.facing;
        self.subject_heading = s.heading as i16;
        self.subject_turn_speed = s.turn_speed;
        self.subject_facing_width = 1365;
        self.subject_radius = 45056;
    }
}

/// `v` held to `min..=max`, `min` tested first.
fn clamp(v: i32, min: i32, max: i32) -> i32 {
    if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    }
}

/// The value at `x` on the line through the points `y`, spread evenly over `min_x..max_x` (the ends held), as the
/// game interpolates it. The game's tables space their points at least 1 apart.
pub(crate) fn polyline(y: &[i32], x: i32, min_x: i32, max_x: i32) -> i32 {
    let last = y.len() as i32 - 1;
    if x >= max_x {
        return y[last as usize];
    }
    if x < min_x {
        return y[0];
    }
    let width = max_x.wrapping_sub(min_x) / last;
    let offset = x.wrapping_sub(min_x);
    let into = offset % width;
    let segment = offset / width;
    if segment >= last {
        y[last as usize]
    } else if segment < 0 {
        y[0]
    } else {
        let a = y[segment as usize].wrapping_mul(width.wrapping_sub(into));
        let b = y[segment as usize + 1].wrapping_mul(into);
        a.wrapping_add(b) / width
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A sine table of 4096 steps shaped as the game's (sin in 4.12).
    pub(crate) fn data() -> GameData {
        let sine = (0..4096).map(|i| ((i as f64 / 4096.0 * std::f64::consts::TAU).sin() * 4096.0).round() as i16).collect();
        GameData { sine, ..GameData::default() }
    }

    /// The camera tables as the player's disc holds them (convert/src/tables3d.rs's tests).
    pub(crate) fn tables() -> CameraTables {
        let all = RoadArea { min_x: -7680, max_x: 7680, min_z: -7680, max_z: 7680 };
        CameraTables {
            auto_move: Movement { accel_xz: 40960, accel_y: 12288, max_speed_xz: 24576, max_speed_y: 8192 },
            auto_turn: Turning { accel_x: 4915, accel_y: 9011, max_speed_x: 901, max_speed_y: 2867 },
            self_view_turn: Turning { accel_x: 6881, accel_y: 12615, max_speed_x: 1802, max_speed_y: 5734 },
            clear_radii: [16384, 16384, 15155, 13107, 11059, 9420, 7782, 6144, 6144],
            settle_pitches: [0, 170, 682, 1251, 1251],
            no_roads: CameraRoad {
                switch_area: all,
                area: all,
                size: 2,
                height_mode: 3,
                max_y: 96,
                min_y: -96,
                look_height: 8,
                lens_flare: 1,
                ..CameraRoad::default()
            },
            no_near_road: NoNearRoad { area: all, switch_area: all, ..NoNearRoad::default() },
        }
    }

    #[test]
    fn start_clears_the_camera_rail() {
        let d = data();
        let mut cam = Camera::default();
        let mut switches = CAMERA_RAIL | 8;
        cam.start_in_map(&d, &[], 0, &tables(), [4096, 0, 8192], &mut switches, 224);
        // The rail read (the through-door camera starts at the next frame) and cleared; the other switches kept.
        assert!(cam.start_through_door);
        assert_eq!(switches, 8);
        // Facing heading 0: 1.5 metres behind (-z) and 1.7 up (Y down); still, everything warped.
        assert_eq!(cam.position, [4096, -6963, 8192 - 6144]);
        assert_eq!(cam.target, cam.position);
        assert_eq!(cam.flags, flag::WARP_ALL);
        assert_eq!(cam.ideal_heading, -2048);
        assert!(cam.active);
        assert_eq!(cam.projection, 224);
        assert_eq!((cam.orbit_roll, cam.orbit_distance, cam.orbit_height), (0, 12288, 0));
        // No roads: the no-roads road alone, and on the no-near road (its road the no-roads road).
        assert_eq!(cam.roads_list, RoadList::NoRoads);
        assert_eq!(cam.current.road, RoadRef { list: RoadList::NoRoads, place: 0 });
        assert_eq!(cam.clear_radius, -1);
        // Started again with the rail off: it stays off.
        cam.warp_behind(&d, [0; 3], &mut switches);
        assert!(!cam.start_through_door);
    }

    #[test]
    fn requests() {
        let d = data();
        let mut cam = Camera::default();
        let mut switches = 0;
        cam.start_in_map(&d, &[], 0, &tables(), [0; 3], &mut switches, 224);
        cam.flags = flag::SUBJECT_IN_VIEW;
        cam.look_at([1, 2, 3], None, true);
        assert_eq!(cam.flags, flag::USER_LOOK | flag::WARP_LOOK);
        assert_eq!(cam.user_turn, tables().auto_turn);
        cam.move_to([4, 5, 6], None, false);
        assert_eq!(cam.flags, flag::USER_LOOK | flag::WARP_LOOK | flag::USER_MOVE);
        assert_eq!(cam.target, [4, 5, 6]);
        cam.back_to_auto(true, 224);
        assert_eq!(cam.flags, flag::WARP_ALL);
        assert_eq!(cam.lens_flare(), 1);
    }

    #[test]
    fn polyline_values() {
        let radii = tables().clear_radii;
        // 9 points over half a turn: 256 apart.
        assert_eq!(polyline(&radii, 0, 0, 2048), 16384);
        assert_eq!(polyline(&radii, 512, 0, 2048), 15155);
        assert_eq!(polyline(&radii, 640, 0, 2048), (15155 * 128 + 13107 * 128) / 256);
        assert_eq!(polyline(&radii, 4000, 0, 2048), 6144);
        let pitches = tables().settle_pitches;
        assert_eq!(polyline(&pitches, 384, 0, 1024), (170 * 128 + 682 * 128) / 256);
    }
}
