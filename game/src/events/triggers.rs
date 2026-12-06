// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! What starts an event (translation event/triggers.rs): each frame of gameplay the events of the map's table whose
//! story flags allow them are checked in order against where Harry is (a box, a point he faces, a turned box), and how
//! they start (every frame, only while it is not the event already running, by the action button, by an item used
//! there); the first that starts is the running event, and its play state the one the game goes to.

use engine::controller::Buttons;
use super::{ItemTrigger, set_story_flag, story_flag};
use crate::environment::{DARK, FLASHLIGHT_ALLOWED};
use crate::play::{Point, RunningEvent};
use crate::records::maps::{Map, Point as MapPoint};
use crate::{PlayState, World, maths};

/// How an event triggers: every frame, Harry in a box, Harry near a point facing it, Harry in a turned box facing
/// along it, Harry in a turned box.
const EVERY_FRAME: i8 = 0;
const IN_BOX: i8 = 1;
const FACING_POINT: i8 = 2;
const FACING_IN_TURNED_BOX: i8 = 3;
const IN_TURNED_BOX: i8 = 4;

/// How it starts once triggered: only while it is not the event already running, by the action button, by an item
/// used there.
const EXCLUSIVE: u8 = 1;
const BUTTON: u8 = 2;
const ITEM: u8 = 3;

/// The play states the table names that the triggers test: a map's load, a room's load, a story flag set.
const LOAD_AREA: u8 = 5;
const LOAD_AREA_NEXT: u8 = 6;
const SET_FLAG: u8 = 11;

/// The first of the story flags that mark the paper map (their events start again once done).
const FIRST_MAP_MARK: i32 = 867;

/// The action button in the options' controls.
const ACTION: usize = 3;

/// Harry's states from the kick to the last damage or grab state: he is busy in them.
const KICK_ENEMY: i32 = 5;
const GET_UP_BACK: i32 = 50;

/// The play state the table's number `n` names (15 and above: none).
fn play_state_of(n: u8) -> Option<PlayState> {
    use PlayState::*;
    const ORDER: [PlayState; 15] = [
        Gameplay,
        OptionsMenu,
        StatusMenu,
        MapScreen,
        Movie,
        LoadArea,
        LoadAreaNext,
        ReadMessage,
        SaveMenuOpen,
        SaveMenu,
        EventCall,
        EventSetFlag,
        EventPlaySound,
        GameOver,
        Paused,
    ];
    ORDER.get(n as usize).copied()
}

/// A map point's values by name.
fn point_of(p: &MapPoint) -> Point {
    Point {
        x: p.x,
        z: p.z,
        paper_map: p.paper_map,
        room_music: p.room_music,
        loading_screen: p.loading_screen,
        heading: p.parameter_0,
        param_1: p.parameter_1,
    }
}

/// The running map's converted record.
fn running_map(w: &World) -> Option<&Map> {
    w.data.maps.map(&w.map.name)
}

/// The running map's point `n` by name (a point at 0 where the map has none).
pub fn map_point(w: &World, n: usize) -> Point {
    if let Some((moved, point)) = w.track.moved_point {
        if moved == n {
            return point;
        }
    }
    running_map(w).and_then(|m| m.points.get(n)).map(point_of).unwrap_or_default()
}

/// Runs event `index` of the running map next: its values copied from the map's records (its target the point at its
/// parameter, its door the point at its map point), its play state and its parameter.
fn choose(w: &mut World, index: usize) {
    let Some(map) = running_map(w) else { return };
    let e = &map.events[index];
    let at = |n: u8| match w.track.moved_point {
        Some((moved, point)) if moved == n as usize => point,
        _ => map.points.get(n as usize).map(point_of).unwrap_or_default(),
    };
    let event = RunningEvent {
        index,
        parameter: e.parameter as u32,
        done_flag: e.done_flag as i32,
        transition_flags: e.transition_flags as u32,
        map: e.map as u32,
        sound_pair: e.sound_pair,
        map_point: e.point,
        camera_rail: e.camera_rail,
        target: at(e.parameter),
        door: at(e.point),
    };
    let play_state = play_state_of(e.play_state);
    w.play.event = Some(event);
    w.play.event_play_state = play_state;
    w.play.event_parameter = event.parameter;
}

/// Whether Harry is busy: dead, aiming, kicking or stomping, or in a damage or grab state.
fn harry_busy(w: &World) -> bool {
    let h = &w.harry;
    h.health <= 0 || h.aiming != 0 || (KICK_ENEMY..=GET_UP_BACK).contains(&h.state)
}

/// Whether the action button was pressed this frame.
fn action_pressed(w: &World) -> bool {
    let pressed = w.input.pads.first().map_or(Buttons::NONE, |p| p.pressed);
    pressed.any(w.options.controls[ACTION])
}

/// Picks the event to run: the one of an item Harry just used in its trigger, else the first of the table whose story
/// flags, trigger and way of starting allow it (`no_button`: no button events this frame). An event that only sets a
/// flag sets it here. None: no event, and no play state asked for (translation triggers.rs:66-163).
pub(super) fn update(w: &mut World, no_button: bool) {
    let used = w.events.used_item;
    if used != 0 {
        let found = w.events.item_triggers.iter().find(|t| t.item == used).map(|t| t.event);
        w.events.last_used_item = used;
        w.events.used_item = 0;
        w.events.item_triggers.clear();
        if let Some(index) = found {
            choose(w, index);
            return;
        }
        set_none(w);
        return;
    }
    w.events.item_triggers.clear();
    w.events.last_used_item = 0;
    let count = running_map(w).map_or(0, |m| m.events.len());
    for index in 0..count {
        let Some(e) = running_map(w).map(|m| m.events[index].clone()) else { break };
        let needed = e.needed_flag as i32;
        let done = e.done_flag as i32;
        if needed != 0 && !story_flag(w, needed) {
            continue;
        }
        // A done event is skipped, except the map markings' events (not exclusive, not only setting a flag).
        if done != 0 && story_flag(w, done) && !(done >= FIRST_MAP_MARK && e.start != EXCLUSIVE && e.play_state != SET_FLAG)
        {
            continue;
        }
        if e.trigger == EVERY_FRAME {
            choose(w, index);
            return;
        }
        if e.start == BUTTON && (!action_pressed(w) || no_button || harry_busy(w)) {
            continue;
        }
        let point = running_map(w).and_then(|m| m.points.get(e.point as usize)).cloned().unwrap_or_default();
        let triggered = match e.trigger {
            IN_BOX => {
                let half_width = (point.parameter_0 as i32).wrapping_mul(1024);
                let half_depth = (point.parameter_1 as i32).wrapping_mul(1024);
                let [x, _, z] = w.harry.position;
                x.wrapping_sub(point.x).wrapping_abs() <= half_width && z.wrapping_sub(point.z).wrapping_abs() <= half_depth
            }
            FACING_POINT => facing_point(w, &point),
            FACING_IN_TURNED_BOX => facing_in_turned_box(w, &point),
            IN_TURNED_BOX => in_turned_box(w, &point),
            _ => true,
        };
        if !triggered {
            continue;
        }
        if e.start == EXCLUSIVE && w.play.event.map(|r| r.index) == Some(index) {
            w.play.event_play_state = None;
            return;
        }
        if e.start == ITEM {
            w.events.item_triggers.push(ItemTrigger { item: e.needed_item, event: index });
            continue;
        }
        // In the dark without the flashlight, the button starts only area changes (and events with parameter 0-1).
        let env = &w.environment;
        if e.start == BUTTON
            && env.current.preset.flags & FLASHLIGHT_ALLOWED != 0
            && !env.flashlight_on
            && (env.blended[0].preset.flags & DARK != 0 || env.blended[1].preset.flags & DARK != 0)
            && e.play_state != LOAD_AREA
            && e.play_state != LOAD_AREA_NEXT
            && e.parameter > 1
        {
            continue;
        }
        if e.play_state == SET_FLAG {
            set_story_flag(w, done);
            break;
        }
        choose(w, index);
        return;
    }
    set_none(w);
}

/// Item `item` used from the inventory: kept for its event when an item event Harry stands in this frame wants it (the
/// next frame's triggers run that event). Whether one wants it (else the item cannot be used here) (translation
/// items/menu.rs `use_item`'s search).
pub fn use_item_here(w: &mut World, item: u8) -> bool {
    let wanted = w.events.item_triggers.iter().any(|t| t.item == item);
    if wanted {
        w.events.used_item = item;
    }
    wanted
}

/// No event, no play state asked for, parameter 0.
fn set_none(w: &mut World) {
    w.play.event = None;
    w.play.event_play_state = None;
    w.play.event_parameter = 0;
}

/// Whether Harry faces `point` within 30 degrees, 0.8 or nearer from the point an eighth ahead of him (found once a
/// tick; translation triggers.rs:169-194).
pub fn facing_point(w: &mut World, point: &MapPoint) -> bool {
    let tick = w.clock.ticks as i32;
    if tick > w.events.ahead_tick {
        let heading = w.harry.rotation[1] as i32;
        let [x, _, z] = w.harry.position;
        w.events.ahead = [x.wrapping_sub(maths::sin(&w.data, heading) >> 3), z.wrapping_sub(maths::cos(&w.data, heading) >> 3)];
        w.events.ahead_tick = tick;
    }
    const REACH: i32 = 3276;
    let dx = point.x.wrapping_sub(w.events.ahead[0]);
    if dx.wrapping_abs() > REACH {
        return false;
    }
    let dz = point.z.wrapping_sub(w.events.ahead[1]);
    if dz.wrapping_abs() > REACH {
        return false;
    }
    if dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz)) > REACH * REACH {
        return false;
    }
    let mut turn = (w.harry.rotation[1] as i32).wrapping_sub(maths::atan2(dx, dz));
    if turn >= 2048 {
        turn -= 4096;
    }
    turn.wrapping_abs() <= 341
}

/// Whether Harry stands in the turned box of `point` (heading `parameter_0`, a 256th of a turn; length
/// `parameter_1`), facing across its long side. The original's sums, in 32 bits (translation triggers.rs:200-228).
pub fn facing_in_turned_box(w: &World, point: &MapPoint) -> bool {
    let d = &w.data;
    let heading = w.harry.rotation[1] as i32;
    let [hx, _, hz] = w.harry.position;
    let box_heading = ((point.parameter_0 as i32) << 4) as i16 as i32;
    let length = point.parameter_1 as i32;
    let ahead_x = maths::sin(d, heading) >> 1;
    let half_x = maths::cos(d, box_heading).wrapping_neg().wrapping_mul(length) >> 4;
    let dx = point.x.wrapping_sub(hx);
    let (x0, x1) = (dx.wrapping_sub(half_x), dx.wrapping_add(half_x));
    if ahead_x.max(0) < x0.min(x1) || ahead_x.min(0) > x0.max(x1) {
        return false;
    }
    let ahead_z = maths::cos(d, heading) >> 1;
    let half_z = maths::sin(d, box_heading).wrapping_mul(length) >> 4;
    let dz = point.z.wrapping_sub(hz);
    let (z0, z1) = (dz.wrapping_sub(half_z), dz.wrapping_add(half_z));
    if ahead_z.max(0) < z0.min(z1) || ahead_z.min(0) > z0.max(z1) {
        return false;
    }
    let cross = |ax: i32, az: i32, bx: i32, bz: i32| ax.wrapping_mul(bz).wrapping_sub(bx.wrapping_mul(az));
    cross(x0, z0, ahead_x, ahead_z) <= 0
        && cross(x1, z1, ahead_x, ahead_z) >= 0
        && x0.wrapping_neg().wrapping_mul(z1.wrapping_sub(z0)).wrapping_add(x1.wrapping_sub(x0).wrapping_mul(z0)) >= 0
        && ahead_x
            .wrapping_sub(x0)
            .wrapping_mul(z1.wrapping_sub(z0))
            .wrapping_sub(x1.wrapping_sub(x0).wrapping_mul(ahead_z.wrapping_sub(z0)))
            < 1
}

/// Whether Harry stands in the turned box of `point`: heading `parameter_0` (a 256th of a turn), half its width
/// `parameter_1` times 256 across and 4.0 along (translation triggers.rs:234-255).
pub fn in_turned_box(w: &World, point: &MapPoint) -> bool {
    let d = &w.data;
    let [hx, _, hz] = w.harry.position;
    let half = (point.parameter_1 as i32) << 8;
    let dx = hx.wrapping_sub(point.x);
    if (point.parameter_1 as i32) << 9 < dx.wrapping_abs() {
        return false;
    }
    let dz = hz.wrapping_sub(point.z);
    if half * 2 < dz.wrapping_abs() {
        return false;
    }
    let angle = ((point.parameter_0 as i32) << 20).wrapping_neg() >> 16;
    let sin = maths::sin(d, angle);
    let along = dx.wrapping_neg().wrapping_mul(sin).wrapping_add(dz.wrapping_mul(maths::cos(d, angle))) >> 12;
    // Compared unsigned: behind the point counts as far.
    if along as u32 > 16384 {
        return false;
    }
    let cos = maths::cos(d, angle);
    let across = dx.wrapping_mul(cos).wrapping_add(dz.wrapping_mul(maths::sin(d, angle))) >> 12;
    half >= across.wrapping_abs()
}

#[cfg(test)]
mod tests {
    use engine::controller::Buttons;

    use super::*;
    use crate::events::testing::{map0_s00, point, world};
    use crate::input::Pad;

    /// Runs the triggers as a gameplay frame does.
    fn frame(w: &mut World, no_button: bool) {
        update(w, no_button);
    }

    /// map0_s00's first events in order (its table, the translation's rule): entry 0 every frame on a new game (flag 1
    /// not set); once flag 1 is set, Harry in point 7's box starts entry 1; with flag 2 the movie (entry 5), then entry
    /// 6 with flag 3; with flag 4 entry 7 only sets flag 12 (none picked), and entry 8 then starts in point 11's box.
    #[test]
    fn map0_s00_first_events_in_order() {
        let mut w = world(map0_s00());
        frame(&mut w, false);
        let e = w.play.event.unwrap();
        assert_eq!((e.index, e.parameter, e.done_flag), (0, 2, 1));
        assert_eq!((w.play.event_play_state, w.play.event_parameter), (Some(PlayState::EventCall), 2));
        set_story_flag(&mut w, 1);
        // Away from every box: none.
        w.harry.position = [0, 0, 0];
        frame(&mut w, false);
        assert_eq!((w.play.event, w.play.event_play_state, w.play.event_parameter), (None, None, 0));
        // In point 7's box (x -40960, z 589824; 2 by 1 metres either way).
        w.harry.position = [-40960 + 8192, 0, 589824 - 4096];
        frame(&mut w, false);
        assert_eq!((w.play.event.unwrap().index, w.play.event_parameter), (1, 3));
        set_story_flag(&mut w, 2);
        frame(&mut w, false);
        assert_eq!((w.play.event.unwrap().index, w.play.event_play_state), (5, Some(PlayState::Movie)));
        set_story_flag(&mut w, 3);
        frame(&mut w, false);
        assert_eq!(w.play.event.unwrap().index, 6);
        set_story_flag(&mut w, 4);
        // Entry 7 (point 10's turned box) only sets flag 12; no event picked.
        w.harry.position = [-253952, 0, 368640];
        frame(&mut w, false);
        assert!(story_flag(&w, 12));
        assert_eq!((w.play.event, w.play.event_play_state), (None, None));
        // With flag 12 entry 8 starts in point 11's turned box.
        w.harry.position = [-253952, 0, 409600 + 8192];
        frame(&mut w, false);
        assert_eq!((w.play.event.unwrap().index, w.play.event_parameter), (8, 7));
    }

    /// A box trigger (triggers.rs:107-112): within the half sizes on both axes, its edges included; one past is out.
    #[test]
    fn box_trigger() {
        let mut w = world(map0_s00());
        set_story_flag(&mut w, 1);
        for (x, z, inside) in [
            (-40960 + 8192, 589824 + 4096, true),
            (-40960 - 8192, 589824 - 4096, true),
            (-40960 + 8193, 589824, false),
            (-40960, 589824 + 4097, false),
        ] {
            w.harry.position = [x, 0, z];
            frame(&mut w, false);
            assert_eq!(w.play.event.map(|e| e.index) == Some(1), inside, "at ({x}, {z})");
        }
    }

    /// Picking an event fills the running event: its index, done flag, transition flags, its target (the point at its
    /// parameter) and door (the point at its map point), and its play state; entry 33 (the map change) to map 1 with
    /// arrival point 4.
    #[test]
    fn picking_fills_the_running_event() {
        let mut map = map0_s00();
        map.points[4] = point(-151552, 1024000, 64, 2);
        map.points[4].loading_screen = 3;
        let mut w = world(map);
        set_story_flag(&mut w, 26);
        set_story_flag(&mut w, 1);
        frame(&mut w, false);
        let e = w.play.event.unwrap();
        assert_eq!((e.index, e.done_flag, e.map, e.parameter, e.map_point), (33, 0, 1, 4, 0));
        let target = Point { x: -151552, z: 1024000, loading_screen: 3, heading: 64, param_1: 2, ..Point::default() };
        assert_eq!(e.target, target);
        assert_eq!((e.door.x, e.door.z, e.door.paper_map, e.door.loading_screen, e.door.heading), (-25395, 657408, 1, 1, 128));
        assert_eq!((w.play.event_play_state, w.play.event_parameter), (Some(PlayState::LoadArea), 4));
        // Entry 1's values: transition flags 1, done flag 2, its door point 7.
        let mut w = world(map0_s00());
        set_story_flag(&mut w, 1);
        w.harry.position = [-40960, 0, 589824];
        frame(&mut w, false);
        let e = w.play.event.unwrap();
        assert_eq!((e.index, e.done_flag, e.transition_flags, e.map_point), (1, 2, 1, 7));
        assert_eq!((e.door.x, e.door.z, e.door.heading, e.door.param_1), (-40960, 589824, 8, 4));
    }

    /// An exclusive event already running is not picked again: the running event stays and no play state is asked
    /// for (triggers.rs:129-132).
    #[test]
    fn exclusive_event_running_asks_for_no_play_state() {
        let mut w = world(map0_s00());
        for flag in [1, 2, 3, 4, 12] {
            set_story_flag(&mut w, flag);
        }
        w.harry.position = [-253952, 0, 409600];
        frame(&mut w, false);
        let running = w.play.event.unwrap();
        assert_eq!((running.index, w.play.event_play_state), (8, Some(PlayState::EventCall)));
        frame(&mut w, false);
        assert_eq!((w.play.event, w.play.event_play_state, w.play.event_parameter), (Some(running), None, 7));
    }

    /// With no_button, a button event is never picked, even with the action button pressed; without, it is (entry 4,
    /// facing point 5's turned box on the button).
    #[test]
    fn no_button_picks_no_button_event() {
        let mut map = map0_s00();
        // Only entry 4 may start: the entries before it need flags not set.
        for e in &mut map.events[..4] {
            e.needed_flag = 999;
        }
        let mut w = world(map);
        w.options.controls[ACTION] = Buttons::SOUTH;
        w.input.pads = vec![Pad { pressed: Buttons::SOUTH, ..Pad::default() }];
        // Half a metre before point 5's box (heading 192/256 of a turn: it runs along z), facing it (+x).
        w.harry.position = [123289 - 2048, 0, 630784];
        w.harry.rotation[1] = 1024;
        w.harry.health = 4096;
        frame(&mut w, true);
        assert_eq!((w.play.event, w.play.event_play_state), (None, None));
        frame(&mut w, false);
        assert_eq!((w.play.event.unwrap().index, w.play.event_parameter), (4, 5));
        // Busy (aiming): no button event.
        w.harry.aiming = 1;
        frame(&mut w, false);
        assert_eq!(w.play.event, None);
        // Not pressed: none.
        w.harry.aiming = 0;
        w.input.pads[0].pressed = Buttons::NONE;
        frame(&mut w, false);
        assert_eq!(w.play.event, None);
    }

    /// The facing trigger: within 0.8 of the point an eighth ahead of Harry and within 30 degrees of facing it.
    #[test]
    fn facing_a_point() {
        let mut w = world(map0_s00());
        w.clock.ticks = 1;
        let p = point(0, 4096, 0, 0);
        // Facing +z (heading 0) half a metre before it: ahead point z = -512, the point 1.125 metres off: too far.
        w.harry.position = [0, 0, 0];
        assert!(!facing_point(&mut w, &p));
        // The ahead point is kept for the tick: Harry moved nearer, still measured from the old one.
        w.harry.position = [0, 0, 2048];
        assert!(!facing_point(&mut w, &p));
        w.clock.ticks = 2;
        assert!(facing_point(&mut w, &p));
        // Turned 45 degrees away: no.
        w.harry.rotation[1] = 512;
        w.clock.ticks = 3;
        assert!(!facing_point(&mut w, &p));
    }

    /// An item event (entry 1 made one wanting item 64 in point 7's box): Harry in the box, the trigger is listed (no
    /// event picked); the item it wants used from the inventory is kept and starts it the next frame, the last item
    /// used named; another item is not wanted there; out of the box none is.
    #[test]
    fn item_used_in_its_trigger() {
        let mut map = map0_s00();
        map.events[1].start = ITEM;
        map.events[1].needed_item = 64;
        let mut w = world(map);
        set_story_flag(&mut w, 1);
        w.harry.position = [-40960, 0, 589824];
        frame(&mut w, false);
        assert_eq!((w.play.event, w.events.item_triggers.len()), (None, 1));
        assert!(!use_item_here(&mut w, 65));
        assert!(use_item_here(&mut w, 64));
        frame(&mut w, false);
        assert_eq!((w.play.event.unwrap().index, w.play.event_parameter), (1, 3));
        assert_eq!((w.events.used_item, w.events.last_used_item, w.events.item_triggers.len()), (0, 64, 0));
        frame(&mut w, false);
        assert_eq!(w.events.last_used_item, 0);
        w.harry.position = [0, 0, 0];
        frame(&mut w, false);
        assert!(!use_item_here(&mut w, 64));
    }
}
