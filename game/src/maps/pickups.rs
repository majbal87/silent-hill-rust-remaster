// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The pick-ups the places share (facts: the translation's maps/mod.rs `take_from_floor`, each place's
//! `take_pickup`, and event/screen.rs `take_paper_map`): one rule each, every place's items, story flags and messages
//! its own data. A place's event calls the rule with its values: `take_pickup` with its table of common pick-ups by map
//! point, `take_from_floor` with the item, its count, its flag and its message, `take_paper_map` with the paper map,
//! its flag and its message. The items taken by hand (`events::take_item`) are the event commands' own.
//!
//! **The paper-map pacing, kept (the owner's limit).** Picking up a paper map sets the game's least frames a tick to 1
//! as the map is shown: from then the game runs 60 ticks a second, each half as long, until something sets it back
//! (the next area's load). Carried unchanged from Version 1 (event/screen.rs:289, and the café's own town map at
//! maps/map0_s01.rs:746, which is the café's event).
//!
//! **A paper map picked up is shown as the game shows it** (`bring_up_paper_map`, `show_paper_map`,
//! `put_paper_map_away`, for every paper map picked up, the café's town map too): its picture is read as the map comes
//! up and drawn whole over the screen at the pick-up's brightness each frame it is shown, on the paper map's screen of
//! 448 lines (the paper map screen's), then play's 224 lines again once it is put away. The screen's lines are the
//! game's own: the question is written for them (its text in half height, two lines a row) and the game's rules read
//! the screen's height while it is shown, as they do on the paper map screen. The game waits inside the step for the
//! picture's read (the queue empty) before the question: that wait is the calling event's own, through its place's
//! wait for loads (the café's town map does it, map0_s01.rs `AfterLoads::TownMap`; `take_paper_map` returns true on
//! that step and the place waits, then calls `ask_about_paper_map`, as map2_s00 does).
//!
//! Removed: the console's drive seek before the picture, the screen memory the paper map covered kept aside and put
//! back, the buffer swap and the interlaced fields (the screen's 448 lines are kept: the game's layout).

use engine::Services;

use crate::events::{
    self, AnimCommand, CommonPickup, FADE_AUTO, FADE_BLACK, FADE_START, ItemCommand, Walker, item_command,
    take_common_item,
};
use crate::items::{PaperMapShown, picked_up};
use crate::screens::paper_map;
use crate::{PlayState, World, fade, harry, next_play_step, next_play_step_at, set_play_state, set_play_step};

/// A common pick-up of a place: the map point its event names, what it is, its story flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pickup {
    pub point: u8,
    pub kind: CommonPickup,
    pub flag: i32,
}

/// The pick-up of the running event's map point in the place's table `pickups`; a point the table does not name is a
/// first aid kit with no flag (every place's own rule).
pub fn take_pickup(w: &mut World, s: &mut Services<'_>, pickups: &[Pickup]) {
    let point = w.play.event.map_or(0, |e| e.map_point);
    let (kind, flag) = pickups.iter().find(|p| p.point == point).map_or((CommonPickup::FirstAidKit, 0), |p| (p.kind, p.flag));
    take_common_item(w, s, kind, flag);
}

/// Harry's animations bending down and standing up.
pub const BEND_DOWN: i32 = 59;
pub const STAND_UP: i32 = 60;

/// The steps the floor pick-up's question leads to: take it, leave it; and the step taking goes on to.
const TAKE: i32 = 6;
const LEAVE: i32 = 7;
const STANDING_UP: i32 = 8;

/// An item on the floor, taken bending down (on the step): Harry stops while its model is asked for, bends down, and it
/// turns on screen with the question `message`; yes adds `count` of it; no clears its story flag (`taken`, set while
/// asked) again. Harry stands up and is free.
pub fn take_from_floor(w: &mut World, s: &mut Services<'_>, item: u8, count: i32, taken: i32, message: i32) {
    let step = w.states.play_steps[0];
    match step {
        0 | 1 => {
            if step == 0 {
                harry::freeze(w, s);
                item_command(w, s, ItemCommand::ReadModel, item, 0, false);
                next_play_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 | 3 => {
            if step == 2 {
                events::animate(w, AnimCommand::SetState, Walker::Harry, BEND_DOWN, false);
                next_play_step(w);
            }
            item_command(w, s, ItemCommand::AwaitModel, item, 0, false);
        }
        4 => events::animate(w, AnimCommand::AwaitEnd, Walker::Harry, 0, false),
        5 => {
            if picked_up::animate(w) {
                events::show_message(w, s, true, message, TAKE, LEAVE, 0, false);
            }
            w.save.set_story_flag(taken);
        }
        TAKE => {
            item_command(w, s, ItemCommand::Add, item, count, false);
            set_play_step(w, STANDING_UP);
        }
        LEAVE | STANDING_UP => {
            if step == LEAVE {
                w.save.clear_story_flag(taken);
                next_play_step(w);
            }
            events::play_to_end(w, Walker::Harry, STAND_UP);
        }
        _ => {
            harry::unfreeze(w, s, 0);
            set_play_state(w, PlayState::Gameplay);
        }
    }
}

/// The paper map's brightness while it is shown (the picture's level, 128 its own).
const PAPER_MAP_LEVEL: u8 = 88;

/// The steps the paper map's question leads to (on the sub-step): take it, leave it.
const TAKE_MAP: i32 = 4;
const LEAVE_MAP: i32 = 5;

/// The other paper maps a paper map picked up gives, by paper map: their bits.
fn maps_also_given(map: i32) -> u32 {
    match map {
        6 => 1 << 5 | 1 << 7 | 1 << 8 | 1 << 9 | 1 << 10 | 1 << 11 | 1 << 12,
        17 => 1 << 18 | 1 << 19 | 1 << 21 | 1 << 22 | 1 << 23,
        16 => 1 << 20,
        13 => 1 << 14,
        2 => 1 << 3,
        _ => 0,
    }
}

/// Paper map `map` picked up comes up: its picture asked for, the screen set to the paper map's 448 lines.
pub fn bring_up_paper_map(w: &mut World, s: &mut Services<'_>, map: i32) {
    paper_map::read_map_picture(w, s, map);
    fade::init_screen(w, s.canvas, paper_map::MAP_SCREEN);
}

/// Paper map `map` shown this frame while it is picked up: its picture whole over the screen at the pick-up's
/// brightness (from the frame its read is in).
pub fn show_paper_map(w: &mut World, s: &mut Services<'_>, map: i32) {
    w.items.paper_map = Some(PaperMapShown { map, level: PAPER_MAP_LEVEL });
    paper_map::draw_still(w, s.canvas, PAPER_MAP_LEVEL);
}

/// The paper map picked up put away: none shown, play's screen of 224 lines again.
pub fn put_paper_map_away(w: &mut World, s: &mut Services<'_>) {
    w.items.paper_map = None;
    fade::init_screen(w, s.canvas, paper_map::PLAY_SCREEN);
}

/// Picking up paper map `map` (on the sub-step; the world's clock stopped every frame of it): Harry stops and the
/// picture fades out; the paper map comes up and is shown with the question `message`, the game now at 60 ticks a
/// second (the paper-map pacing, kept); taking it gives it (and the maps it includes) and sets story flag `flag`. The
/// map fades out, is put away, then the game fades back in and Harry is free. True on the step the map comes up: the
/// calling place waits for the picture's read through its own place's wait, then calls `ask_about_paper_map` (the
/// original's wait inside this step).
#[must_use = "on the step the map comes up the place waits for its picture, then asks about it"]
pub fn take_paper_map(w: &mut World, s: &mut Services<'_>, map: i32, flag: i32, message: i32) -> bool {
    w.clock.delta_time = 0;
    let step = w.states.play_steps[1];
    match step {
        0 | 1 => {
            if step == 0 {
                harry::freeze(w, s);
                next_play_step_at(w, 1);
            }
            w.items.paper_map = None;
            events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, 0, true);
        }
        2 | 3 => {
            if step == 2 {
                bring_up_paper_map(w, s, map);
                // The paper-map pacing (the owner's limit, kept): 60 ticks a second from here.
                w.clock.min_frames = 1;
                events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
                next_play_step_at(w, 1);
                return true;
            }
            ask_about_paper_map(w, s, map, message);
        }
        TAKE_MAP | LEAVE_MAP => {
            if step == TAKE_MAP {
                give_paper_map(w, map);
                w.save.set_story_flag(flag);
                next_play_step_at(w, 1);
            }
            show_paper_map(w, s, map);
            events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, 0, true);
        }
        _ => {
            put_paper_map_away(w, s);
            events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
            harry::unfreeze(w, s, 0);
            set_play_state(w, PlayState::Gameplay);
        }
    }
    false
}

/// The paper map picked up shown with its question `message` (the sub-step's answer: take it, leave it).
pub fn ask_about_paper_map(w: &mut World, s: &mut Services<'_>, map: i32, message: i32) {
    show_paper_map(w, s, map);
    events::show_message(w, s, true, message, TAKE_MAP, LEAVE_MAP, 0, true);
}

/// Paper map `map` is Harry's, with the maps it includes. A paper map past the save's word of them (none the game
/// has: it has 24) is none, and the log says so (the original reached the story flags after them).
fn give_paper_map(w: &mut World, map: i32) {
    if !(0..32).contains(&map) {
        eprintln!("[pickups] paper map {map} does not exist; none given");
        return;
    }
    w.save.paper_maps |= 1 << map;
    w.save.paper_maps |= maps_also_given(map);
}

#[cfg(test)]
mod tests {
    use engine::controller::Buttons;

    use super::*;
    use crate::events::items_testing::{frame, message_world};
    use crate::input::Pad;
    use crate::play::RunningEvent;
    use crate::saves::ItemSlot;
    use crate::saves::record::{INVENTORY_SLOTS, NEW_GAME_SLOTS};

    fn pickup_world() -> World {
        let mut w = message_world();
        let mut d = (*w.data).clone();
        d.item_sort_keys = crate::items::testing::sort_keys();
        w.data = std::sync::Arc::new(d);
        w.save.items = vec![ItemSlot::default(); INVENTORY_SLOTS];
        w.save.slots_used = NEW_GAME_SLOTS;
        w.options.controls[0] = Buttons::SOUTH;
        w.options.controls[1] = Buttons::EAST;
        w.states.play_state = PlayState::EventCall;
        w.clock.min_frames = 2;
        w
    }

    fn press(w: &mut World, buttons: Buttons) {
        w.input.pads = vec![Pad { held: buttons, pressed: buttons, ..Pad::default() }];
    }

    /// The place's table by the event's map point: point 13 a health drink with flag 71; a point not named a first aid
    /// kit with no flag (the question asked: the flag set while asking is flag 0's).
    #[test]
    fn pickup_by_point() {
        let table = [Pickup { point: 13, kind: CommonPickup::HealthDrink, flag: 71 }];
        let mut w = pickup_world();
        w.play.event = Some(RunningEvent { map_point: 13, ..RunningEvent::default() });
        w.states.play_steps[1] = 3;
        frame(&mut w, |w, s| take_pickup(w, s, &table));
        assert_eq!(crate::items::testing::held(&w), [(crate::items::HEALTH_DRINK, 1)]);
        let mut w = pickup_world();
        w.play.event = Some(RunningEvent { map_point: 14, ..RunningEvent::default() });
        w.states.play_steps[1] = 3;
        frame(&mut w, |w, s| take_pickup(w, s, &table));
        assert_eq!(crate::items::testing::held(&w), [(crate::items::FIRST_AID_KIT, 1)]);
    }

    /// The floor pick-up's steps when taken: the answer (step 6) adds the item and goes to standing up (8), past the
    /// leaving step's flag clearing; the steps after standing up give Harry back.
    #[test]
    fn floor_pickup_taken_and_left() {
        let mut w = pickup_world();
        w.states.play_steps[0] = TAKE;
        frame(&mut w, |w, s| take_from_floor(w, s, 162, 0, 72, 40));
        assert_eq!((w.states.play_steps[0], crate::items::testing::held(&w)), (STANDING_UP, vec![(162, 0)]));
        let mut w = pickup_world();
        w.save.set_story_flag(72);
        w.states.play_steps[0] = LEAVE;
        frame(&mut w, |w, s| take_from_floor(w, s, 162, 0, 72, 40));
        assert_eq!((w.states.play_steps[0], w.save.story_flag(72)), (STANDING_UP, false));
        w.states.play_steps[0] = STANDING_UP + 1;
        frame(&mut w, |w, s| take_from_floor(w, s, 162, 0, 72, 40));
        assert_eq!(w.states.play_state, PlayState::Gameplay);
    }

    /// The floor pick-up's start: Harry frozen, the step on to his wait (a still Harry moves it on at once).
    #[test]
    fn floor_pickup_start() {
        let mut w = pickup_world();
        frame(&mut w, |w, s| take_from_floor(w, s, 162, 0, 72, 40));
        assert!(w.harry.control_disabled);
        assert_eq!(w.states.play_steps[0], 2);
    }

    /// The paper map: the clock stopped every frame; shown (the world standing still under it) from the third sub-step
    /// at 60 ticks a second (the paper-map pacing) on the paper map's screen of 448 lines; taken: the map and the ones
    /// it includes are Harry's and the flag is set; then play on play's screen of 224 lines, the pacing left as it is.
    #[test]
    fn paper_map_taken() {
        let mut w = pickup_world();
        w.clock.delta_time = 136;
        frame(&mut w, |w, s| {
            assert!(!take_paper_map(w, s, 2, 73, 5));
        });
        assert_eq!((w.clock.delta_time, w.states.play_steps[1], w.items.paper_map), (0, 1, None));
        w.states.play_steps[1] = 2;
        let (waits, _) = frame(&mut w, |w, s| take_paper_map(w, s, 2, 73, 5));
        assert!(waits, "the place waits for the picture's read here");
        assert_eq!((w.clock.min_frames, w.states.play_steps[1]), (1, 3));
        w.sound.requests.music_flags = 0;
        frame(&mut w, |w, s| ask_about_paper_map(w, s, 2, 5));
        assert_eq!(w.items.paper_map, Some(PaperMapShown { map: 2, level: 88 }));
        assert_ne!(w.sound.requests.music_flags & crate::play::MUSIC_PAUSE, 0, "the world stands still under the map");
        assert_eq!(w.view.screen, paper_map::MAP_SCREEN);
        // The question shown all at once, then yes.
        press(&mut w, Buttons::SOUTH);
        for _ in 0..10 {
            if w.states.play_steps[1] == TAKE_MAP {
                break;
            }
            frame(&mut w, |w, s| {
                assert!(!take_paper_map(w, s, 2, 73, 5));
            });
        }
        assert_eq!((w.states.play_steps[1], w.save.paper_maps), (TAKE_MAP, 0));
        frame(&mut w, |w, s| {
            assert!(!take_paper_map(w, s, 2, 73, 5));
        });
        assert_eq!((w.save.paper_maps, w.save.story_flag(73), w.states.play_steps[1]), (0b1100, true, 5));
        w.states.play_steps[1] = 6;
        frame(&mut w, |w, s| {
            assert!(!take_paper_map(w, s, 2, 73, 5));
        });
        assert_eq!((w.states.play_state, w.items.paper_map, w.clock.min_frames), (PlayState::Gameplay, None, 1));
        assert_eq!(w.view.screen, paper_map::PLAY_SCREEN);
        assert!(!w.harry.control_disabled);
    }

    /// The maps a paper map includes; a paper map past the save's word is none.
    #[test]
    fn maps_included() {
        let mut w = pickup_world();
        give_paper_map(&mut w, 6);
        assert_eq!(w.save.paper_maps, 1 << 6 | 1 << 5 | 0b11_1111 << 7);
        give_paper_map(&mut w, 40);
        assert_eq!(w.save.paper_maps, 1 << 6 | 1 << 5 | 0b11_1111 << 7);
    }
}
