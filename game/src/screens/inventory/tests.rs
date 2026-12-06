// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The inventory screen's rules, step by step, on a world with the tests' item tables and the game's sine.

use std::path::Path;
use std::sync::Arc;

use engine::Services;
use engine::controller::Buttons;

use super::flow::{self, set_commands};
use super::{EQUIPPED, command, part, step};
use crate::items::{self, EMPTY};
use crate::records::items::ItemTexts;
use crate::saves::ItemSlot;
use crate::saves::record::{INVENTORY_SLOTS, NEW_GAME_SLOTS};
use crate::{GameData, GameState, World};

/// The fade's idle and faded-out steps (fade.rs).
const FADE_IDLE: i32 = 1;
const FADE_OUT_DONE: i32 = 5;

/// The tests' item texts: a name and a description for the health drink, the knife and the handgun.
fn texts() -> ItemTexts {
    let mut t = ItemTexts { names: vec![Vec::new(); 195], descriptions: vec![Vec::new(); 195], tilts: vec![[0, 0]; 195], ..Default::default() };
    t.names[0] = b"Health_drink(s)".to_vec();
    t.descriptions[0] = b"Supplies\n\t\tnutrition.".to_vec();
    t.names[128 - 32] = b"Kitchen_knife".to_vec();
    t.names[160 - 32] = b"Handgun".to_vec();
    t
}

/// The controls of the first button layout the tests need: enter (south or start), cancel (west, east or north),
/// action (south), item (select).
fn controls() -> [Buttons; 14] {
    let mut c = [Buttons::NONE; 14];
    c[flow::ENTER] = Buttons(Buttons::SOUTH.0 | Buttons::START.0);
    c[flow::CANCEL] = Buttons(Buttons::WEST.0 | Buttons::EAST.0 | Buttons::NORTH.0);
    c[flow::ACTION] = Buttons::SOUTH;
    c[11] = Buttons::SELECT;
    c
}

/// A world in the inventory: the tests' sort keys and magazines, the game's sine, the inventory `slots` (item, count),
/// the slot chosen 0, Harry at full health, the fade idle, the player's controller connected.
fn world(slots: &[(u8, u8)]) -> World {
    let d = GameData {
        item_sort_keys: items::testing::sort_keys(),
        magazines: items::testing::magazines(),
        sine: crate::chars::testing::sine(),
        item_texts: texts(),
        ..GameData::default()
    };
    let mut w = World::new(Arc::new(d));
    w.save.items = vec![ItemSlot::default(); INVENTORY_SLOTS];
    for (i, &(item, count)) in slots.iter().enumerate() {
        w.save.items[i] = ItemSlot { item, count, ..ItemSlot::default() };
    }
    w.save.slots_used = NEW_GAME_SLOTS.max(slots.len() as u8);
    w.harry.health = 100 << 12;
    w.states.game_state = GameState::InventoryScreen;
    w.input.pads = vec![Default::default()];
    w.options.controls = controls();
    w.sound.requests.recording = true;
    w
}

/// One step of the screen, the controller pressing `pressed` (held too) this step; the fade kept idle.
fn step_with(w: &mut World, s: &mut Services<'_>, pressed: Buttons) {
    let pad = &mut w.input.pads[0];
    pad.pressed = pressed;
    pad.held = pressed;
    pad.repeated = Buttons::NONE;
    if w.fade.status != FADE_OUT_DONE {
        w.fade.status = FADE_IDLE;
    }
    s.canvas.begin();
    flow::update(w, s);
}

fn run(f: impl FnOnce(&mut Services<'_>)) {
    crate::chars::testing::with_services(Path::new("/nonexistent"), f)
}

/// Opened and stepped until the frame has reached the ring.
fn opened(w: &mut World, s: &mut Services<'_>) {
    step_with(w, s, Buttons::NONE);
    assert_eq!(w.states.steps[1], step::RING);
    for _ in 0..8 {
        step_with(w, s, Buttons::NONE);
    }
    assert_eq!(w.inventory.frame_step, 8);
}

/// Each item's command by the game's rule.
#[test]
fn commands_by_item() {
    let mut w = world(&[(32, 1), (64, 1), (83, 1), (66, 1), (100, 1), (128, 1), (160, 10), (163, 1), (192, 15), (224, 1), (225, 1)]);
    w.save.equipped_weapon = 160;
    set_commands(&mut w);
    let commands: Vec<u8> = w.save.items[..12].iter().map(|s| s.command).collect();
    use command::*;
    assert_eq!(commands, [USE_HEALTH, USE, LOOK, USE_LOOK, UNUSABLE, EQUIP, UNEQUIP_RELOAD, EQUIP, RELOAD, ON_OFF, ON_OFF, NONE]);
    w.save.equipped_weapon = 128;
    w.save.map = 29;
    set_commands(&mut w);
    assert_eq!((w.save.items[5].command, w.save.items[6].command, w.save.items[10].command), (UNEQUIP, EQUIP_RELOAD, UNUSABLE));
}

/// Opening: the ring's seven slots around the slot chosen (three before it, round the 8 shown), the equipped weapon's
/// slot raised 2.5 m, the frame from the start, the ring next; nothing drawn on the opening step; from the options the
/// selection is Option.
#[test]
fn opening() {
    let mut w = world(&[(32, 1), (128, 1), (160, 10)]);
    w.save.equipped_weapon = 128;
    w.items.selected = 1;
    w.items.weapon.attack = 0;
    w.states.previous = GameState::Options;
    w.inventory.health.flicker_row = 77;
    run(|s| {
        step_with(&mut w, s, Buttons::NONE);
        assert!(s.canvas.draws().is_empty(), "the opening step draws nothing");
    });
    let slots: Vec<i32> = w.inventory.shown.iter().map(|s| s.slot).collect();
    assert_eq!(slots, [6, 7, 0, 1, 2, 3, 4, 1]);
    assert_eq!(w.inventory.shown[EQUIPPED].place, [0, -640, 0]);
    assert_eq!((w.states.steps[1], w.inventory.selection, w.inventory.previous_part), (step::RING, part::OPTIONS, part::OPTIONS as i32));
    assert_eq!((w.inventory.shown_selected, w.inventory.opened_with_attack), (1, 0));
    let h = &w.inventory.health;
    assert_eq!((h.scan_row, h.band_row, h.flicker_row), (32, super::health::NO_BAND, 77));
    assert_eq!(w.save.items[1].command, command::UNEQUIP);
}

/// Back from the Options or the Map the cursor starts there with the ring's held turning off (from the status load, on
/// the ring, kept): going up with Left held, the ring turns only once the frame has reached it.
#[test]
fn the_turning_off_back_from_options_or_map() {
    for (previous, scrolling) in
        [(GameState::Options, false), (GameState::PaperMapScreen, false), (GameState::LoadStatusScreen, true)]
    {
        let mut w = world(&[(32, 1), (128, 1), (160, 10)]);
        w.states.previous = previous;
        run(|s| step_with(&mut w, s, Buttons::NONE));
        assert_eq!(w.inventory.scrolling, scrolling, "{previous:?} opened");
    }
    let mut w = world(&[(32, 1), (128, 1), (160, 10)]);
    w.states.previous = GameState::Options;
    run(|s| {
        opened(&mut w, s);
        step_with(&mut w, s, Buttons::MOVE_UP);
        assert_eq!(w.inventory.selection, part::RING);
        let selected = w.items.selected;
        // A frame with Left held, not pressed.
        let held_left = |w: &mut World, s: &mut Services<'_>| {
            let pad = &mut w.input.pads[0];
            (pad.pressed, pad.held, pad.repeated) = (Buttons::NONE, Buttons::MOVE_LEFT, Buttons::NONE);
            w.fade.status = FADE_IDLE;
            s.canvas.begin();
            flow::update(w, s);
        };
        while w.inventory.frame_step < 7 {
            held_left(&mut w, s);
            assert_eq!(w.items.selected, selected, "not turned half way (frame {})", w.inventory.frame_step);
        }
        held_left(&mut w, s);
        assert_ne!(w.items.selected, selected, "turned once there");
    });
}

/// The ring settled: the chosen item 4 m in front, a quarter of a metre down; the others curving away by the sine,
/// turned by a third of their offset; beyond three slots out of sight. The selected item turns 16 a step, the
/// equipped weapon 32 the other way.
#[test]
fn ring_settled() {
    let mut w = world(&[(32, 1), (33, 1), (34, 1)]);
    run(|s| opened(&mut w, s));
    let shown = w.inventory.shown;
    // Slot 0 chosen: shown 3; slot 1 is one after it (offset 1), slot 5 (shown 0) is three before.
    assert_eq!(shown[3].place, [0, 64, -1024]);
    let sin = |a: i32| crate::maths::sin(&w.data, a);
    assert_eq!(shown[4].place, [sin(1024 / 3) / 3, 64, sin(1024 >> 2).abs() - 1024]);
    assert_eq!(shown[4].turn, (-1024 / 3) as i16);
    assert_eq!(shown[0].place, [sin(-3072 / 3) / 3, 64, sin(-3072 >> 2).abs() - 1024]);
    // Eight steps of the ring: the chosen item turned by 16 each, the equipped weapon by 32.
    assert_eq!(shown[3].turn, -8 * 16);
    assert_eq!(shown[EQUIPPED].turn, 8 * 32);
}

/// Right turns the ring a slot over 8 steps: the slot chosen moves on at once, the ring's shown slot after the turn;
/// the item that left the ring's reach shows the new slot three on.
#[test]
fn turning_right() {
    let mut w = world(&[(32, 1), (33, 1), (34, 1), (64, 1), (65, 1), (66, 1), (67, 1), (68, 1), (69, 1), (70, 1)]);
    run(|s| {
        opened(&mut w, s);
        let before: Vec<i32> = w.inventory.shown.iter().map(|s| s.slot).collect();
        assert_eq!(before[..7], [7, 8, 9, 0, 1, 2, 3]);
        step_with(&mut w, s, Buttons::MOVE_RIGHT);
        assert_eq!((w.items.selected, w.inventory.shown_selected), (1, 0));
        let after: Vec<i32> = w.inventory.shown.iter().map(|s| s.slot).collect();
        assert_eq!(after[..7], [4, 8, 9, 0, 1, 2, 3], "slot 7 (four before the new choice) shows slot 4");
        assert_eq!(w.inventory.scroll, 1);
        for n in 2..8 {
            step_with(&mut w, s, Buttons::NONE);
            assert_eq!((w.inventory.scroll, w.inventory.shown_selected), (n, 0));
        }
        step_with(&mut w, s, Buttons::NONE);
        assert_eq!((w.inventory.scroll, w.inventory.shown_selected), (0, 1));
    });
    assert_eq!(w.inventory.shown[4].place, [0, 64, -1024]);
}

/// Equipping the knife: enter on the ring opens its commands, enter equips: it grows in over 9 steps (an eighth a
/// step), then it is the save's weapon, the screen back on the ring and its command unequip.
#[test]
fn equipping() {
    let mut w = world(&[(32, 1), (128, 1)]);
    w.items.selected = 1;
    run(|s| {
        opened(&mut w, s);
        step_with(&mut w, s, Buttons::SOUTH);
        assert_eq!(w.inventory.selection, part::ITEM_COMMANDS);
        for _ in 0..8 {
            step_with(&mut w, s, Buttons::NONE);
        }
        // The command's first frame runs in the step it is chosen.
        step_with(&mut w, s, Buttons::SOUTH);
        assert_eq!(w.states.steps[1], step::EQUIP);
        let mut scales = vec![w.inventory.shown[EQUIPPED].scale];
        for _ in 0..8 {
            step_with(&mut w, s, Buttons::NONE);
            scales.push(w.inventory.shown[EQUIPPED].scale);
        }
        assert_eq!(scales, [512, 1024, 1536, 2048, 2560, 3072, 3584, 4096, 4096]);
    });
    assert_eq!((w.states.steps[1], w.inventory.selection), (step::RING, part::RING));
    assert_eq!((w.save.equipped_weapon, w.items.weapon.attack, w.items.weapon.slot, w.items.weapon.loaded), (128, 0, 1, 1));
    assert_eq!(w.save.items[1].command, command::UNEQUIP);
    assert_eq!(w.inventory.shown[EQUIPPED].slot, 1);
}

/// Reloading the equipped handgun (3 loaded, 20 spare): 15 and 8 after, both slots counted again; nothing used up,
/// back to the ring after 9 steps.
#[test]
fn reloading_the_equipped_gun() {
    let mut w = world(&[(160, 3), (192, 20)]);
    w.save.equipped_weapon = 160;
    w.items.weapon = items::Weapon { attack: 32, loaded: 3, spare: 20, slot: 0 };
    run(|s| {
        opened(&mut w, s);
        w.inventory.selection = part::ITEM_COMMANDS;
        w.inventory.command = 1;
        step_with(&mut w, s, Buttons::SOUTH);
        assert_eq!(w.states.steps[1], step::RELOAD_EQUIPPED);
        for _ in 0..9 {
            step_with(&mut w, s, Buttons::NONE);
        }
    });
    assert_eq!((w.items.weapon.loaded, w.items.weapon.spare), (15, 8));
    assert_eq!((w.save.items[0].count, w.save.items[1].count), (15, 8));
    assert_eq!((w.states.steps[1], w.inventory.ammo_slot), (step::RING, 1));
}

/// Reloading from the bullets (the handgun not equipped) with too few: the gun takes them all, the bullets shrink away
/// and their slot is emptied.
#[test]
fn reloading_from_the_ammo_used_up() {
    let mut w = world(&[(160, 10), (192, 2)]);
    w.items.selected = 1;
    run(|s| {
        opened(&mut w, s);
        step_with(&mut w, s, Buttons::SOUTH);
        for _ in 0..8 {
            step_with(&mut w, s, Buttons::NONE);
        }
        step_with(&mut w, s, Buttons::SOUTH);
        assert_eq!(w.states.steps[1], step::RELOAD_OTHER);
        let scale = |w: &World| w.inventory.shown.iter().find(|x| x.slot == 1).unwrap().scale;
        let mut scales = vec![scale(&w)];
        for _ in 0..8 {
            step_with(&mut w, s, Buttons::NONE);
            scales.push(scale(&w));
        }
        assert_eq!(scales[..3], [3584, 3072, 2560]);
    });
    assert_eq!((w.save.items[0].count, w.save.items[1].item), (12, EMPTY));
    assert_eq!(w.states.steps[1], step::RING);
}

/// The handgun selected takes its last bullets: the bullets' slot shrinks from the first step (the original shrank the
/// gun on that one), then is emptied.
#[test]
fn reloading_the_gun_from_its_last_bullets() {
    let mut w = world(&[(160, 10), (192, 2)]);
    run(|s| {
        opened(&mut w, s);
        w.inventory.selection = part::ITEM_COMMANDS;
        w.inventory.command = 1;
        step_with(&mut w, s, Buttons::SOUTH);
        assert_eq!(w.states.steps[1], step::RELOAD_OTHER);
        let scale = |w: &World, slot: i32| w.inventory.shown.iter().find(|x| x.slot == slot).unwrap().scale;
        assert_eq!((scale(&w, 0), scale(&w, 1)), (4096, 3584));
        for _ in 0..8 {
            step_with(&mut w, s, Buttons::NONE);
        }
    });
    assert_eq!((w.save.items[0].count, w.save.items[1].item, w.states.steps[1]), (12, EMPTY, step::RING));
}

/// A health drink used: 40 health back (never past 100), its sound, one fewer; the last one shrinks away.
#[test]
fn a_health_drink() {
    let mut w = world(&[(32, 2)]);
    w.harry.health = 50 << 12;
    run(|s| {
        opened(&mut w, s);
        w.inventory.selection = part::ITEM_COMMANDS;
        step_with(&mut w, s, Buttons::SOUTH);
        assert_eq!((w.states.steps[1], w.inventory.selection), (step::HEALTH, part::HEALTH));
        step_with(&mut w, s, Buttons::NONE);
        assert_eq!((w.harry.health, w.save.items[0].count), (90 << 12, 1));
        assert!(w.sound.requests.played.contains(&1325));
        for _ in 0..8 {
            step_with(&mut w, s, Buttons::NONE);
        }
        assert_eq!(w.states.steps[1], step::RING);
        w.inventory.selection = part::ITEM_COMMANDS;
        w.inventory.frame_step = 8;
        step_with(&mut w, s, Buttons::SOUTH);
        for _ in 0..9 {
            step_with(&mut w, s, Buttons::NONE);
        }
    });
    assert_eq!((w.harry.health, w.save.items[0].item), (100 << 12, EMPTY));
}

/// The item's name written a letter a step, then its description two a step; a new item starts over.
#[test]
fn the_item_text() {
    let mut w = world(&[(32, 1), (128, 1)]);
    run(|s| {
        step_with(&mut w, s, Buttons::NONE);
        let mut steps = 0;
        while w.states.play_steps[1] == super::item_text::NAME {
            step_with(&mut w, s, Buttons::NONE);
            steps += 1;
            assert!(steps < 100);
        }
        // "Health_drink(s)": 14 glyphs (the space is none): the 15th step ends it.
        assert_eq!((steps, w.inventory.name_shown), (15, 100));
        step_with(&mut w, s, Buttons::NONE);
        assert_eq!(w.inventory.name_shown, 0, "the ring's item: the name's count starts again");
        while w.states.play_steps[1] == super::item_text::DESCRIPTION {
            step_with(&mut w, s, Buttons::NONE);
        }
        assert_eq!((w.states.play_steps[1], w.inventory.description_shown), (super::item_text::BOTH, 100));
        w.items.selected = 1;
        w.inventory.shown_selected = 1;
        step_with(&mut w, s, Buttons::NONE);
        assert_eq!((w.states.play_steps[1], w.inventory.name_shown), (super::item_text::NAME, 1));
    });
    assert!(super::item_text::ends_within(b"A_b!", 4), "three glyphs: the space is none, ! is drawn as one");
    assert!(!super::item_text::ends_within(b"A_b!", 3));
    assert!(super::item_text::ends_within(b"\n\t", 1));
}

/// The health picture: at full health no random draw; hurt, one a step (and one more as a row starts flickering); the
/// scan line moves faster the more he is hurt.
#[test]
fn the_health_picture() {
    let mut w = world(&[(32, 1)]);
    run(|s| step_with(&mut w, s, Buttons::NONE));
    let seed = w.random.seed;
    let row = w.inventory.health.scan_row;
    super::health::step(&mut w);
    assert_eq!((w.random.seed, w.inventory.health.scan_row), (seed, row + 1));
    w.harry.health = 5 << 12;
    let mut draws = 0;
    for _ in 0..20 {
        let before = w.random.clone();
        let flicker = w.inventory.health.flicker_step;
        super::health::step(&mut w);
        let mut r = before.clone();
        r.next();
        draws += 1;
        if flicker == 0 && w.inventory.health.flicker_step == 1 {
            r.next();
            draws += 1;
        }
        assert_eq!(r, w.random);
    }
    assert!(draws > 20, "at 5 health a flicker starts often");
    let row = w.inventory.health.scan_row;
    super::health::step(&mut w);
    assert_eq!(w.inventory.health.scan_row, (row + 3) % 164);
}

/// The paper map part: no map says so, and enter refuses; the item button leaves for the game.
#[test]
fn the_map_part() {
    let mut w = world(&[(32, 1)]);
    run(|s| {
        opened(&mut w, s);
        w.inventory.selection = part::MAP;
        step_with(&mut w, s, Buttons::SOUTH);
        assert_eq!(w.inventory.map_message, Some(super::MapMessage::NoMap));
        assert_eq!(w.states.steps[1], step::RING);
        assert!(w.sound.requests.played.contains(&1304));
        step_with(&mut w, s, Buttons::SELECT);
        assert_eq!(w.states.steps[1], step::TO_GAME);
    });
}

/// The paper map chosen with its map in hand: its markings read as the screen fades out (the map button's play state
/// reads them the same way), so the marks Harry made show on it.
#[test]
fn the_map_chosen_reads_its_markings() {
    let mut w = world(&[(32, 1)]);
    let mut d = (*w.data).clone();
    d.paper_maps.marking_files = vec![-1, 0];
    w.data = Arc::new(d);
    w.save.paper_map = 1;
    w.save.paper_maps = 1 << 1;
    run(|s| {
        opened(&mut w, s);
        w.inventory.selection = part::MAP;
        assert_eq!(w.paper_map.markings_picture, None);
        step_with(&mut w, s, Buttons::SOUTH);
        assert_eq!(w.states.steps[1], step::TO_MAP);
        assert!(w.paper_map.markings_picture.is_some(), "the markings asked for");
    });
}

/// "Can't use it here": the radio in the sewers; the item's text says it (the play state's sub-step 3).
#[test]
fn cant_use_here() {
    let mut w = world(&[(225, 1)]);
    w.save.map = 29;
    run(|s| {
        opened(&mut w, s);
        step_with(&mut w, s, Buttons::SOUTH);
        assert!(w.sound.requests.played.contains(&1304));
    });
    assert_eq!((w.states.steps[1], w.states.play_steps[1]), (step::RING, super::item_text::CANT_USE));
}

/// The red liquid (the Aglaophotis) in the park's last place frees only Cybil: beside her it is used and sets story
/// flag 448; beside a Larval Stalker (kind 6) in the same first place, "can't use it here" (an original bug fixed, Nov 15).
#[test]
fn the_red_liquid_only_on_cybil() {
    for (kind, used) in [(crate::chars::npc::MONSTER_CYBIL, true), (6, false)] {
        let mut w = world(&[(102, 1)]);
        w.save.map = 37;
        w.harry.position = [100, 0, 100];
        w.chars.list = vec![crate::chars::Character { kind, used: true, position: [100, 0, 100], ..Default::default() }];
        run(|s| {
            opened(&mut w, s);
            w.inventory.selection = part::ITEM_COMMANDS;
            step_with(&mut w, s, Buttons::SOUTH);
        });
        assert_eq!(w.save.story_flag(448), used, "kind {kind}");
        assert_eq!(w.states.play_steps[1] == super::item_text::CANT_USE, !used, "kind {kind}");
    }
}

/// A note looked at: the picture opens over 32 steps (the queue empty), shows until cancel once fully shown, closes,
/// back on the ring.
#[test]
fn looking_at_a_note() {
    let mut w = world(&[(83, 1)]);
    run(|s| {
        opened(&mut w, s);
        w.inventory.selection = part::ITEM_COMMANDS;
        step_with(&mut w, s, Buttons::SOUTH);
        assert_eq!((w.states.steps[1], w.inventory.selection, w.inventory.picture), (step::INSPECT, part::INSPECTION, Some(1981)));
        s.loads.settle();
        w.files.update(s.loads, s.textures);
        let mut n = 0;
        while w.states.steps[1] == step::INSPECT {
            step_with(&mut w, s, Buttons::NONE);
            n += 1;
            assert!(n < 100);
        }
        assert_eq!((n, w.states.steps[1]), (31, step::INSPECT_SHOWN), "the opening's first step was the choice's");
        while w.inventory.opening < 64 {
            step_with(&mut w, s, Buttons::NONE);
        }
        step_with(&mut w, s, Buttons::EAST);
        assert_eq!(w.states.steps[1], step::INSPECT_CLOSE);
        for _ in 0..17 {
            step_with(&mut w, s, Buttons::NONE);
        }
    });
    assert_eq!((w.states.steps[1], w.inventory.selection, w.inventory.opening), (step::RING, part::RING, 0));
}

/// Leaving: the item button fades out to the game; once faded, the weapon chosen is Harry's (none: no attack), the
/// inventory packed, the game state the game; the held item a scripted state put away is shown again.
#[test]
fn leaving_for_the_game() {
    let mut w = world(&[(32, 1), (128, 1)]);
    w.save.equipped_weapon = 128;
    w.harry.aiming = 1;
    w.items.held.hidden = true;
    run(|s| {
        opened(&mut w, s);
        step_with(&mut w, s, Buttons::SELECT);
        assert_eq!(w.states.steps[1], step::TO_GAME);
        w.fade.status = FADE_OUT_DONE;
        for _ in 0..10 {
            if w.states.game_state != GameState::InventoryScreen {
                break;
            }
            w.clock.wait_frames = 0;
            s.loads.settle();
            flow::update(&mut w, s);
        }
    });
    assert_eq!(w.states.game_state, GameState::InGame);
    assert_eq!((w.items.weapon.attack, w.items.held.item, w.items.held.hidden), (0, 128, false));
}

/// Before the screen: the gun's ammo written back to its slots, its spare to its ammo's (an emptied ammo slot packed
/// away), the trail cleared.
#[test]
fn prepared() {
    let mut w = world(&[(160, 0), (192, 0), (32, 1)]);
    w.items.weapon = items::Weapon { attack: 32, loaded: 7, spare: 0, slot: 0 };
    w.inventory.trail[2][1] = [5, 5];
    run(|s| flow::prepare(&mut w, s));
    assert_eq!(items::testing::held(&w), [(32, 1), (160, 7)]);
    assert_eq!(w.inventory.trail, [[[0i16; 2]; 4]; 4]);
}

/// The trail eases from the part it comes from to the part selected, there once the frame's step is 8.
#[test]
fn the_trail() {
    let mut w = world(&[(32, 1)]);
    w.inventory.selection = part::EXIT;
    w.inventory.previous_part = part::RING as i32;
    w.inventory.frame_step = 0;
    super::draw::step_trail(&mut w);
    assert_eq!(w.inventory.trail[0], [[-32, -52], [-32, 76], [32, 76], [32, -52]]);
    w.inventory.frame_step = 8;
    super::draw::step_trail(&mut w);
    assert_eq!(w.inventory.trail[0], [[-48, 185], [-48, 209], [48, 209], [48, 185]]);
    assert_eq!(w.inventory.trail[1][0], [-32, -52]);
}

/// The original's dead end, fixed (RULES 5): the knife put away during a quick turn made while aiming left his upper
/// body aiming with nothing, and an attack press then started an attack that never ends, locking him in place. Now
/// the turn goes on as the plain turn (its animation the same), his upper body turning with it, not aiming. With the
/// knife kept, the turn made while aiming goes on as before.
#[test]
fn a_weapon_put_away_in_a_quick_turn_made_while_aiming() {
    use crate::harry::{lower, state, upper};
    for (kept, turn, plain) in [
        (false, lower::AIM_QUICK_TURN_RIGHT, lower::QUICK_TURN_RIGHT),
        (false, lower::AIM_QUICK_TURN_LEFT, lower::QUICK_TURN_LEFT),
        (true, lower::AIM_QUICK_TURN_RIGHT, lower::QUICK_TURN_RIGHT),
    ] {
        let mut w = world(&[(32, 1), (128, 1)]);
        w.items.weapon.attack = if kept { 0 } else { -1 };
        w.inventory.opened_with_attack = 0;
        w.save.equipped_weapon = if kept { 128 } else { 0 };
        let h = &mut w.harry;
        (h.state, h.upper_state, h.lower_state, h.aiming) = (state::NONE, upper::AIM, turn, 1);
        (h.upper.anim.status, h.upper.anim.keyframe, h.upper.state_step) = (57, 600, 1);
        (h.anim.status, h.anim.keyframe) = (29, 210);
        run(|s| super::leave::equip_chosen(&mut w, s));
        let h = &w.harry;
        assert_eq!((h.anim.status, h.anim.keyframe), (29, 210), "the turn's own animation goes on");
        if kept {
            assert_eq!((w.items.weapon.attack, h.upper_state, h.lower_state, h.aiming), (0, upper::AIM, turn, 1));
            assert_eq!((h.upper.anim.status, h.upper.state_step), (57, 1));
        } else {
            assert_eq!((w.items.weapon.attack, h.aiming), (-1, 0));
            assert_eq!((h.upper_state, h.lower_state, h.upper.state_step), (plain, plain, 0), "aiming with nothing");
        }
    }
}
