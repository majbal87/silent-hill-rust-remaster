// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The event commands for items (facts: the translation's event/items.rs, Version 2's copy): an item's model asked for
//! the pick-up and shown once the map's files are in, the item put in the inventory, and the pick-up with its question.
//! The steps, sub-steps and their order are the game's: an event's command runs on the play state's counters, waits by
//! returning and moves its counter on when done.
//!
//! The item's model is named for the hand-over (`items::picked_up::model_file`), never read into a buffer: the wait is
//! the game's own (the file queue empty and the chunks in view in), checked once a step, so a model's load never
//! lengthens a step.

use engine::Services;

use super::messages::show_message;
use super::steps::next_step;
use crate::items::{AMPOULE, FIRST_AID_KIT, HANDGUN_BULLETS, HEALTH_DRINK, RIFLE_SHELLS, SHOTGUN_SHELLS, inventory, picked_up};
use crate::play::SESSION_FLAG_5;
use crate::{PlayState, World, chars, harry, map, next_play_step_at, set_play_state, set_play_step_at};

/// The item commands: ask for the item's model (and wait for it), wait until it is in, nothing, add the item, wait (as
/// the second), run the stages from the play state's third counter, and the same starting at adding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemCommand {
    ReadModel,
    AwaitModel,
    Nothing,
    Add,
    AwaitModelToo,
    Staged,
    AddStaged,
}

/// The stages the command runs through, the game's own numbering (on the third counter): asking for the model,
/// waiting for it, adding.
const STAGE_READ: i32 = 0;
const STAGE_AWAIT: i32 = 1;
const STAGE_ADD: i32 = 2;
const STAGE_NOTHING: i32 = 3;

/// Runs item command `command` for `count` of `item`: asking for its model runs on into the wait for it, the wait into
/// the adding, as the original's stages fall through (`sub`: a finished wait moves the sub-step on, else the step).
pub fn item_command(w: &mut World, s: &mut Services<'_>, command: ItemCommand, item: u8, count: i32, sub: bool) {
    use ItemCommand::*;
    if command == AddStaged && w.states.play_steps[2] == 0 {
        set_play_step_at(w, 2, STAGE_ADD);
    }
    let stage = match command {
        ReadModel => STAGE_READ,
        AwaitModel => STAGE_AWAIT,
        Nothing => STAGE_NOTHING,
        Add => STAGE_ADD,
        AwaitModelToo | Staged | AddStaged => w.states.play_steps[2],
    };
    if stage == STAGE_READ {
        // Its model read through the queue (the hand-over names it by the item); the sub-step moves on and back,
        // clearing only the counters under it.
        crate::items::files::read_picked_up_model(w, s, item);
        if command == ReadModel {
            next_play_step_at(w, 1);
            w.states.play_steps[1] = w.states.play_steps[1].wrapping_sub(1);
        }
        next_play_step_at(w, 2);
    }
    if stage == STAGE_READ || stage == STAGE_AWAIT {
        if !map::chunks_loaded(w, s) {
            return;
        }
        picked_up::show(w, item);
        if command == AwaitModel || command == AwaitModelToo {
            next_step(w, sub);
            return;
        }
        next_play_step_at(w, 2);
    }
    if (STAGE_READ..=STAGE_ADD).contains(&stage) {
        set_play_step_at(w, 2, 0);
        if command == Add || command == AddStaged {
            inventory::add(w, item, count as u8);
        }
    }
}

/// Stops the world's clock for the frame while an enemy or anyone else alive is around (a character of a kind from
/// Harry's to the last enemy's with health left), unless the world's time is stopped already.
pub fn stop_time_near_the_living(w: &mut World) {
    if w.play.session_flags & SESSION_FLAG_5 != 0 {
        return;
    }
    let alive = w.chars.list.iter().any(|c| (chars::HARRY..=chars::LAST_ENEMY).contains(&c.kind) && c.health > 0);
    if alive {
        w.clock.delta_time = 0;
    }
}

/// The steps a pick-up's question leads to: take it, leave it.
const TAKE: i32 = 3;
const LEAVE: i32 = -1;

/// Picking up `count` of `item` (on the sub-step): Harry stops, the item's model is asked for and shown turning; once
/// it has grown the question `message` shows. Story flag `flag` is set while asking: taking the item adds it, leaving
/// it clears the flag again. Then back to play.
pub fn take_item(w: &mut World, s: &mut Services<'_>, item: u8, count: i32, flag: i32, message: i32) {
    stop_time_near_the_living(w);
    match w.states.play_steps[1] {
        step @ (0 | 1) => {
            if step == 0 {
                harry::freeze(w, s);
                item_command(w, s, ItemCommand::ReadModel, item, 0, false);
                next_play_step_at(w, 1);
            }
            item_command(w, s, ItemCommand::AwaitModel, item, 0, true);
        }
        2 => {
            if picked_up::animate(w) {
                show_message(w, s, true, message, TAKE, LEAVE, 0, true);
            }
            w.save.set_story_flag(flag);
        }
        step => {
            if step == TAKE {
                item_command(w, s, ItemCommand::Add, item, count, false);
                next_play_step_at(w, 1);
            }
            if w.states.play_steps[1] == LEAVE {
                w.save.clear_story_flag(flag);
            }
            harry::unfreeze(w, s, 0);
            set_play_state(w, PlayState::Gameplay);
        }
    }
}

/// The common pick-ups, as a place's data names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommonPickup {
    FirstAidKit,
    HealthDrink,
    Ampoule,
    HandgunBullets,
    RifleShells,
    ShotgunShells,
}

/// The easy difficulty, and the least ammo times on it.
const EASY: i32 = -1;
const EASY_LEAST_AMMO: i32 = 2;

/// Picking up a common pick-up with story flag `flag`: a first aid kit, a health drink or an ampoule (one, its
/// question), or ammunition: handgun bullets 15, rifle shells 6, shotgun shells 6, times the more-ammo option plus one
/// (on easy at least two).
pub fn take_common_item(w: &mut World, s: &mut Services<'_>, pickup: CommonPickup, flag: i32) {
    let mut times = w.options.more_ammo as i32 + 1;
    if w.save.difficulty == EASY {
        times = times.max(EASY_LEAST_AMMO);
    }
    let (item, count, message) = match pickup {
        CommonPickup::FirstAidKit => (FIRST_AID_KIT, 1, 5),
        CommonPickup::HealthDrink => (HEALTH_DRINK, 1, 6),
        CommonPickup::Ampoule => (AMPOULE, 1, 7),
        CommonPickup::HandgunBullets => (HANDGUN_BULLETS, times.wrapping_mul(15), 8),
        CommonPickup::RifleShells => (RIFLE_SHELLS, times.wrapping_mul(6), 9),
        CommonPickup::ShotgunShells => (SHOTGUN_SHELLS, times.wrapping_mul(6), 10),
    };
    take_item(w, s, item, count, flag, message);
}

/// What the item commands' tests share with the places' pick-ups: the map messages' test world and frame.
#[cfg(test)]
pub(crate) mod testing {
    pub(crate) use super::super::messages::tests::{frame, message_world};
}

#[cfg(test)]
mod tests {
    use engine::controller::Buttons;

    use super::*;
    use crate::events::messages::tests::{frame, message_world};
    use crate::input::Pad;
    use crate::saves::ItemSlot;
    use crate::saves::record::{INVENTORY_SLOTS, NEW_GAME_SLOTS};

    /// map0_s00's messages (5: "There is a First aid kit. Take it?" with yes and no) on a new game's inventory, at
    /// 30 frames a second, the items' tables in.
    fn pickup_world() -> World {
        let mut w = message_world();
        let mut d = (*w.data).clone();
        d.item_sort_keys = crate::items::testing::sort_keys();
        w.data = std::sync::Arc::new(d);
        w.save.items = vec![ItemSlot::default(); INVENTORY_SLOTS];
        w.save.slots_used = NEW_GAME_SLOTS;
        w.options.controls[0] = Buttons::SOUTH;
        w.options.controls[1] = Buttons::EAST;
        w.options.controls[2] = Buttons::START;
        w.states.play_state = PlayState::EventCall;
        w
    }

    fn press(w: &mut World, buttons: Buttons) {
        w.input.pads = vec![Pad { held: buttons, pressed: buttons, ..Pad::default() }];
    }

    /// The frame's end as the play loop has it: the loads settled, the file queue run, a new frame.
    fn end_frame(w: &mut World, s: &mut Services<'_>) {
        s.loads.settle();
        w.files.update(s.loads, s.textures);
        w.files.new_frame();
    }

    /// The map's files settled before the pick-up (its global library asked and in; a test map has none, so its read
    /// ends at once with nothing).
    fn settle(w: &mut World, s: &mut Services<'_>) {
        let mut frames = 0;
        while !map::chunks_loaded(w, s) || w.files.length() != 0 {
            end_frame(w, s);
            frames += 1;
            assert!(frames < 100, "the map's files never settled");
        }
    }

    /// Runs the pick-up of a first aid kit a frame at a time, pressing `answer` once the question is all shown;
    /// the frames to each step, by step.
    fn pick_up(w: &mut World, answer: Buttons) -> Vec<(i32, i32)> {
        crate::chars::testing::with_services(std::path::Path::new("/nonexistent"), |s| {
            settle(w, s);
            let mut steps = Vec::new();
            for f in 0..200 {
                if w.states.play_state == PlayState::Gameplay {
                    return steps;
                }
                let step = w.states.play_steps[1];
                if steps.last().is_none_or(|&(s, _)| s != step) {
                    steps.push((step, f));
                }
                // The question all shown: the answer (down first for "No").
                let rolled_out = w.events.message.rollout == -1 && w.events.message.asked == 5;
                w.input.pads.clear();
                if rolled_out && w.events.message.choice_last == 1 && answer == Buttons::MOVE_DOWN {
                    press(w, if w.events.message.choice_chosen == 0 { Buttons::MOVE_DOWN } else { Buttons::SOUTH });
                } else if rolled_out || step == 2 {
                    press(w, Buttons::SOUTH);
                }
                take_common_item(w, s, CommonPickup::FirstAidKit, 70);
                end_frame(w, s);
            }
            panic!("the pick-up never ended: {steps:?} {:?}", w.states.play_steps);
        })
    }

    /// Taking it: Harry frozen, the model read through the queue (a test's read has no file: in at the next frame), the
    /// item shown growing 8 frames, the question on the 9th, shown whole and answered yes, the kit in the inventory,
    /// flag 70 kept, back to play with Harry free.
    #[test]
    fn taking_a_first_aid_kit() {
        let mut w = pickup_world();
        let steps = pick_up(&mut w, Buttons::SOUTH);
        assert_eq!(steps, [(0, 0), (1, 1), (2, 2), (3, 13)]);
        assert_eq!(steps[2].1, 2, "the model asked on the first frame is in on the second: the growth starts on the third");
        // The kit sorts after the last slot's stale key 0 and moves up to slot 0 by its item and count only: slot 0
        // keeps that key (the game's own pack).
        assert_eq!(w.save.items[0], ItemSlot { item: FIRST_AID_KIT, count: 1, command: 0, sort_key: 0 });
        assert_eq!((w.save.stats.items_picked_up, w.save.story_flag(70)), (1, true));
        assert!(!w.harry.control_disabled);
        assert_eq!((w.items.picked_up.item, w.items.picked_up.step), (FIRST_AID_KIT, picked_up::SHOWN));
    }

    /// Leaving it: no item, the flag set while asking cleared again.
    #[test]
    fn leaving_it() {
        let mut w = pickup_world();
        let steps = pick_up(&mut w, Buttons::MOVE_DOWN);
        assert_eq!(steps.iter().map(|s| s.0).collect::<Vec<_>>(), [0, 1, 2, -1]);
        assert_eq!(w.save.items[0].item, crate::items::EMPTY);
        assert_eq!((w.save.stats.items_picked_up, w.save.story_flag(70)), (0, false));
    }

    /// The ammo's count: 15 bullets times the more-ammo option plus one; on easy at least twice.
    #[test]
    fn ammo_counts() {
        for (more, difficulty, want) in [(0, 0, 15), (2, 0, 45), (0, -1, 30), (3, -1, 60)] {
            let mut w = pickup_world();
            w.options.more_ammo = more;
            w.save.difficulty = difficulty;
            w.states.play_steps[1] = TAKE;
            frame(&mut w, |w, s| take_common_item(w, s, CommonPickup::HandgunBullets, 71));
            assert_eq!((w.save.items[0].item, w.save.items[0].count as i32), (HANDGUN_BULLETS, want));
        }
    }

    /// The staged command: from the third counter, adding when started at adding, nothing past it.
    #[test]
    fn staged_adding() {
        let mut w = pickup_world();
        frame(&mut w, |w, s| item_command(w, s, ItemCommand::AddStaged, 64, 1, false));
        assert_eq!((crate::items::testing::held(&w), w.states.play_steps[2]), (vec![(64, 1)], 0));
        w.states.play_steps[2] = STAGE_NOTHING;
        frame(&mut w, |w, s| item_command(w, s, ItemCommand::Staged, 65, 1, false));
        assert_eq!(crate::items::testing::held(&w), [(64, 1)]);
    }

    /// The clock stops for the frame while someone alive is around, unless the world's time is stopped already.
    #[test]
    fn time_stops_near_the_living() {
        let mut w = pickup_world();
        w.clock.delta_time = 136;
        stop_time_near_the_living(&mut w);
        assert_eq!(w.clock.delta_time, 136);
        w.chars.list.push(chars::Character { kind: 2, health: 4096, ..chars::Character::default() });
        stop_time_near_the_living(&mut w);
        assert_eq!(w.clock.delta_time, 0);
        w.clock.delta_time = 136;
        w.play.session_flags = SESSION_FLAG_5;
        stop_time_near_the_living(&mut w);
        assert_eq!(w.clock.delta_time, 136);
    }
}
