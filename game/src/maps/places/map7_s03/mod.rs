// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The child's room and the last fight (map7_s03). The scene before the fight and the fight's camera are in
//! `before_fight` (the place's event function 2), the endings' own events in `endings` (3 to 8, with the room's values, its
//! objects and the cutscenes' tracks), the cutscenes' light beams and their sparks in `beams`, the blast and the vial's
//! burst in `heat`.
//!
//! Facts: Version 1's maps/map7_s03.rs; the place's file on the disc (the character kinds its header names: the Incubus
//! 22, the Incubator's fight form 23, Cybil 26 and 27, Dahlia 30 and 31, Lisa in blood 33, Alessa 34, the Incubator 36, the
//! bloody Incubator 37, Kaufmann 38 and 39, the little Incubus 41; its music hook's song on entering).
//!
//! The Incubator is kind 36 in both its forms: the game swaps that kind's update between the cutscenes' and the fight's
//! (`chars::incubator::set_fight`), so the header's kind 23 is never a character's here and has no row.

pub mod beams;
pub mod before_fight;
pub mod endings;
pub mod heat;

use engine::Services;

use crate::World;
use crate::chars::{self, npc};
use crate::events::story_flag;
use crate::maps::places::{NONE, Place};
use crate::sound::requests;

/// The place's name.
pub const NAME: &str = "map7_s03";

/// The place's row in the place table.
pub const PLACE: Place = Place {
    name: NAME,
    init_world_objects: Some(init_world_objects),
    update_world_objects: Some(endings::update_world_objects),
    after_camera: Some(after_camera),
    hand_over: Some(hand_over),
    room_music: Some(room_music),
    event: Some(event),
    characters: CHARACTERS,
    ..NONE
};

/// The kinds the place's header names, each with its update.
const CHARACTERS: &[(i32, chars::Update)] = &[
    (endings::INCUBUS, chars::Update::Incubus),
    (npc::CYBIL, chars::Update::Cybil),
    (npc::ENDING_CYBIL, chars::Update::Cybil),
    (npc::DAHLIA, chars::Update::Dahlia),
    (npc::ENDING_DAHLIA, chars::Update::Dahlia),
    (npc::BLOODY_LISA, chars::Update::BloodyLisa),
    (npc::ALESSA, chars::Update::Alessa),
    (npc::INCUBATOR, chars::Update::Incubator),
    (npc::BLOODY_INCUBATOR, chars::Update::BloodyIncubator),
    (npc::KAUFMANN, chars::Update::Kaufmann),
    (npc::ENDING_KAUFMANN, chars::Update::Kaufmann),
    (LITTLE_INCUBUS, chars::Update::LittleIncubus),
];

const LITTLE_INCUBUS: i32 = 41;

/// The vial found: the song on entering goes by it.
const VIAL_FOUND: i32 = 391;
const SONG_WITH_VIAL: i32 = 40;
const SONG_WITHOUT: i32 = 35;

/// The room set up: the beams at no scene, then the room's values.
fn init_world_objects(w: &mut World, s: &mut Services<'_>) {
    beams::reset(w);
    endings::init_world_objects(w, s);
}

/// The place's step after the camera: the beams, then the endings' effect.
fn after_camera(w: &mut World, s: &mut Services<'_>) {
    beams::update(w, s);
    crate::effects::ending::update(w, s);
}

/// The place's own effects handed over: the endings', the blast and the vial's burst.
fn hand_over(w: &World, scene: &mut engine::scene::Frame) {
    endings::hand_over(w, scene);
    heat::hand_over(w, scene);
}

/// The room's music: on entering (`room_song` 1) the song by the vial (40 with it, else 35), else Nowhere's layers (the
/// shared rule of Nowhere's places: the fight's layers follow the boss and flags 575 to 593).
fn room_music(w: &mut World, s: &mut Services<'_>, room_song: u32) {
    if room_song != 0 {
        requests::change_song(w, if story_flag(w, VIAL_FOUND) { SONG_WITH_VIAL } else { SONG_WITHOUT });
    } else {
        crate::sound::nowhere::room_music(w, s, room_song);
    }
}

/// The place's event function `index`.
fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    endings::event(w, s, index);
}
