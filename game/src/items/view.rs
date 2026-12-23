// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! The items shown in 3D, handed to the engine's item view (`engine::scene::ItemView`, rules-track E3; the facts of the
//! translation's items/display.rs and camera.rs, Version 2's copies): the item picked up, turning before the camera on
//! the steps its animation runs, and the inventory's ring and equipped weapon while the inventory shows. It only reads
//! the World.
//!
//! The game draws them with a camera of their own: 40 m back from their origin, unturned, looking ahead, through the
//! world's projection for the item picked up and a projection of 1000 for the inventory. Each is lit by an ambient light
//! (none for the item picked up as it is drawn, a quarter in the inventory) and two white lights from one way: one from
//! its place straight on (its place moved 20000 ahead: along the camera's look through it), one along x. A ring item's
//! two lights are dimmed by its squash (the game takes it off the light's matrix alone, never the shape). The item
//! picked up stands in front of the world and behind every overlay; the inventory's items in front of the health picture
//! (the 3D picture's back entries), behind the selection frame's trail and every overlay: both just in front of the
//! canvas's picture layer.
//!
//! Fixed numbers, who decided them (GUARD.md's four questions): the camera's place (z -10240 of the 256ths), the
//! inventory's projection (1000), the ambient lights (none as drawn and 1024 of 4096), the first light's 20000 ahead
//! and the second's along x, the lights' white (255), the items drawn see-through but for 16 (`SOLID_ITEMS`): the game's own.
//! The light's direction is taken one long and turned against the way it travels as the game's library takes it;
//! its colour byte 255 is one.
//!
//! Left as the game's library has it but not carried: the aspect the game's world-to-view puts into the light's matrix
//! (a facing's height taken at 3822 or 7645 of 4096 before the lights see it). With the first light along the look and
//! the second along x it changes a shade by well under one percent.

use engine::Services;
use engine::scene::{Camera, Id, ItemLight, ItemView, MeshName, Shown, Transform};

use super::picked_up;
use crate::fade::PICTURE_LAYER;
use crate::maths::{self, Order};
use crate::screens::inventory::{self, step};
use crate::{GameState, World};

/// The item camera's place in its own space (256 units a metre: 40 m back), the inventory's projection.
const CAMERA_PLACE: [i32; 3] = [0, 0, -10240];
const INVENTORY_PROJECTION: f32 = 1000.0;
/// The ambient light (4.12): none for the item picked up as it is drawn (docs/notes/item-view.md, Nov 15: the game sets
/// half once as the item is shown, but the world's drawing, which runs before every frame's drawing of the item, sets
/// the ambient light to none for its rooms and the item's drawing never sets it back), a quarter in the inventory (set
/// as the inventory opens; nothing else is drawn in 3D while it shows).
const PICKED_UP_AMBIENT: i32 = 0;
const INVENTORY_AMBIENT: i32 = 1024;
/// The first light from a shown item's place moved this far ahead; the second along x.
const FIRST_LIGHT_AHEAD: i32 = 20000;
const SECOND_LIGHT: [i32; 3] = [4096, 0, 0];
/// The lights' colour bytes (white), 255 one.
const LIGHT_COLOUR: [u8; 3] = [255; 3];
/// Full size (4.12).
const ONE: i32 = 4096;

/// The items drawn without see-through texels blending: the health items, the knife, pipe, hammer, chainsaw, axe, the
/// guns and their ammo, the flashlight, the radio; the game draws the rest see-through (its choice per item shown).
const SOLID_ITEMS: [u8; 16] = [32, 33, 34, 128, 129, 132, 133, 160, 161, 162, 192, 193, 194, 224, 225, 135];

/// The ids of what the item view shows: a ring item by its slot, the equipped weapon by its slot, the item picked up
/// by its item, a results item by its place.
const SHOWN_ID: u16 = 0x130;
const EQUIPPED_ID: u64 = 1 << 16;
const PICKED_UP_ID: u64 = 1 << 17;
const RESULTS_ID: u64 = 1 << 18;

/// The game draws `item` with its see-through texels blending.
pub fn see_through(item: u8) -> bool {
    !SOLID_ITEMS.contains(&item)
}

/// The item view this step: the inventory's items while it shows, else the item picked up on a step its animation
/// ran; none otherwise.
pub fn hand_over(w: &World, s: &mut Services<'_>) {
    let view = if w.states.game_state == GameState::InventoryScreen {
        inventory_view(w)
    } else {
        picked_up_view(w)
    };
    if view.is_some() {
        s.scene.item_view = view;
    }
}

/// The inventory's items as shown, between its opening and the results' steps.
fn inventory_view(w: &World) -> Option<ItemView> {
    let sub_step = w.states.steps[1];
    if sub_step >= step::RESULTS {
        return results_view(w);
    }
    if sub_step == step::OPEN {
        return None;
    }
    let shown = inventory::items_shown(w)
        .into_iter()
        .map(|it| {
            let number = it.slot as u64 | if it.equipped { EQUIPPED_ID } else { 0 };
            shown_item(w, Id::of(SHOWN_ID, number), it.item, it.place, it.angles, it.scale, ONE - it.squash, it.see_through)
        })
        .collect();
    Some(view_of(w, INVENTORY_PROJECTION, INVENTORY_AMBIENT, shown))
}

/// The results screen's items.
fn results_view(w: &World) -> Option<ItemView> {
    let shown: Vec<_> = crate::screens::results::items_shown(w)
        .into_iter()
        .map(|it| {
            let id = Id::of(SHOWN_ID, RESULTS_ID | it.slot as u64);
            shown_item(w, id, it.item, it.place, it.angles, it.scale, ONE, it.see_through)
        })
        .collect();
    Some(view_of(w, INVENTORY_PROJECTION, INVENTORY_AMBIENT, shown))
}

/// The item picked up, on the step its animation ran: at its place, tilted as the item is shown and turned as it was
/// before the step's turn (the game draws it, then turns it on), at its scale.
fn picked_up_view(w: &World) -> Option<ItemView> {
    let p = &w.items.picked_up;
    if p.item == 0 || p.drawn_at != Some(w.clock.ticks) {
        return None;
    }
    let [pitch, roll] = if p.tilted { w.data.item_texts.tilt(p.item as i32) } else { [0, 0] };
    let angles = [pitch, p.drawn_turn, roll];
    let shown = shown_item(w, Id::of(SHOWN_ID, PICKED_UP_ID | p.item as u64), p.item, picked_up::PLACE, angles, p.scale, ONE, see_through(p.item));
    Some(view_of(w, w.view.distance as f32, PICKED_UP_AMBIENT, vec![shown]))
}

/// The view: the item camera through `projection` on the game's screen, the ambient light, `shown`, just in front of
/// the canvas's picture layer.
fn view_of(w: &World, projection: f32, ambient: i32, shown: Vec<Shown>) -> ItemView {
    let camera = Camera {
        world: Transform::from_256ths([[ONE, 0, 0], [0, ONE, 0], [0, 0, ONE]], CAMERA_PLACE),
        distance: projection,
        screen: [w.view.screen.width as f32, w.view.screen.height as f32],
        cut: false,
    };
    let drawn_as = crate::items::files::set_pictures_drawn_as(w);
    ItemView { camera, ambient: engine::scene::fraction_from_q12(ambient), shown, layer: PICTURE_LAYER, drawn_as }
}

/// A view of `shown` on the item camera, at `layer` (a place's own item shown in the same camera as the item picked up: the
/// dial lock).
pub fn view_with(w: &World, projection: f32, ambient: i32, shown: Vec<Shown>, layer: u16) -> ItemView {
    ItemView { layer, ..view_of(w, projection, ambient, shown) }
}

/// Item `item` shown at `place` (256ths), turned by `angles` (pitch, turn, roll: the game's Z-X-Y rotation turned
/// back) and sized by `scale` (4.12, the three axes alike, as the game's library sizes a matrix), lit by its two lights
/// at `light` (4.12) of their white.
#[allow(clippy::too_many_arguments)]
fn shown_item(w: &World, id: Id, item: u8, place: [i32; 3], angles: [i16; 3], scale: i32, light: i32, see_through: bool) -> Shown {
    let turn = maths::rotation(&w.data, angles.map(i32::from), Order::ZxyInverse);
    let sized = turn.map(|row| row.map(|v| ((v as i64 * scale as i64) >> 12) as i32));
    let colour = engine::scene::colour_from_bytes(LIGHT_COLOUR).map(|c| c * engine::scene::fraction_from_q12(light));
    let first = [place[0], place[1], place[2].wrapping_add(FIRST_LIGHT_AHEAD)];
    let lights = [first, SECOND_LIGHT].into_iter().map(|d| ItemLight { direction: one_long(d), colour }).collect();
    Shown { id, mesh: mesh_of(w, item), world: Transform::from_256ths(sized, place), lights, see_through }
}

/// A direction one long (none: nothing).
fn one_long(d: [i32; 3]) -> [f32; 3] {
    let d = d.map(|v| v as f64);
    let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if n > 0.0 { d.map(|v| (v / n) as f32) } else { [0.0; 3] }
}

/// The mesh of `item` as the item view shows it: its model picked up (the items' folder's `UNQxx` file, model 0), or
/// the flashlight in the pocket the owner gave it.
pub fn mesh_of(w: &World, item: u8) -> MeshName {
    // Harry's flashlight in its pocket, as the owner designed it (a feature: chars/on_harry.rs).
    if let Some(mesh) = crate::chars::on_harry::item_view_mesh(w, item) {
        return mesh;
    }
    model_of_file(w, picked_up::model_file(item), 0)
}

/// The models the item view shows when the inventory screen opens (Harry's items, or after an ending the results')
/// read for the drawing with the status screen's load before it (Version 1 shows each from the map's item set, the
/// file it reads there; ours shows each by its picked-up model, `mesh_of`, which no read of the game's brings): on the
/// card by the step the screen first shows them, never popping in. The flashlight's own model (a feature, made in
/// memory) is no file's.
pub fn read_shown_models(w: &World, s: &mut Services<'_>) {
    for item in crate::screens::inventory::items_ahead(w) {
        if crate::chars::on_harry::item_view_mesh(w, item).is_none() {
            s.loads.ask_drawing(model_of_file(w, picked_up::model_file(item), 0).as_str());
        }
    }
}

/// Model `model` of the items' model file `file` (`meshes/<FOLDER>-<NAME>.<model>`, map/meshes.rs).
pub fn model_of_file(w: &World, file: i32, model: usize) -> MeshName {
    let name = usize::try_from(file).ok().and_then(|n| w.data.files.get(n)).map_or_else(
        || format!("file-{file}"),
        |f| format!("{}-{}", f.folder, f.name.split_once('.').map_or(f.name.as_str(), |(n, _)| n)),
    );
    MeshName::new(&format!("meshes/{name}.{model}"))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::chars::testing::with_services;
    use crate::data::FileInfo;
    use crate::saves::ItemSlot;

    /// A world with the game's sine and the picked-up models' files named as the disc names them.
    fn world() -> World {
        let mut files = vec![FileInfo::default(); 1600];
        for (n, name) in [(1515, "UNQ20"), (1516, "UNQ21"), (1576, "UNQ80"), (1583, "UNQA0")] {
            files[n] = FileInfo { folder: "ITEM".into(), name: name.into(), ..FileInfo::default() };
        }
        let data = crate::GameData { sine: crate::chars::testing::sine(), files, ..crate::GameData::default() };
        let mut w = World::new(Arc::new(data));
        w.view.distance = 224;
        w.view.screen = engine::draw2d::Screen { width: 320, height: 224 };
        w
    }

    fn handed(w: &World) -> Option<ItemView> {
        with_services(std::path::Path::new("/nonexistent"), |s| {
            hand_over(w, s);
            s.scene.item_view.take()
        })
    }

    /// The item picked up is shown on the steps its animation runs: its model picked up, 7.31 m before the item
    /// camera (its place 32.69 m ahead of the item space's origin, the camera 40 m back) and 0.25 m down, through the
    /// world's projection on the game's screen, no ambient light, its first light along the look through it and
    /// its second along x, both white, see-through but for the solid items; just in front of the picture layer. Not
    /// on a step it is not animated.
    #[test]
    fn the_item_picked_up() {
        let mut w = world();
        picked_up::show(&mut w, 32);
        assert!(handed(&w).is_none(), "shown, not drawn yet");
        w.clock.ticks = 7;
        w.clock.delta_time_raw = 136;
        picked_up::animate(&mut w);
        let view = handed(&w).expect("drawn this step");
        assert_eq!((view.camera.distance, view.camera.screen, view.ambient, view.layer), (224.0, [320.0, 224.0], 0.0, PICTURE_LAYER));
        assert_eq!(view.camera.world.translation, [0.0, 0.0, -40.0]);
        let shown = &view.shown[0];
        assert_eq!(shown.mesh, MeshName::new("meshes/ITEM-UNQ21.0"));
        assert_eq!(shown.world.translation, [0.0, 0.25, -32.6875]);
        assert!(!shown.see_through);
        // Its first growing frame: twice the half scale of none.
        assert_eq!(shown.world.rotation, [[0.0; 3]; 3]);
        let first = shown.lights[0].direction;
        assert!(first[0] == 0.0 && first[1] > 0.0 && first[1] < 0.006 && first[2] > 0.99, "{first:?}");
        assert_eq!((shown.lights[1].direction, shown.lights[1].colour), ([1.0, 0.0, 0.0], [1.0; 3]));
        w.clock.ticks = 8;
        assert!(handed(&w).is_none(), "a step it is not animated");
        assert!(see_through(76) && !see_through(160));
    }

    /// The inventory's ring and equipped weapon, while the ring shows: through the inventory's projection on its
    /// screen, a quarter of the ambient light, each by its slot (the equipped weapon apart), a ring item's lights dimmed
    /// by its squash; none while the screen opens.
    #[test]
    fn the_inventorys_items() {
        let mut w = world();
        w.view.screen = engine::draw2d::Screen { width: 320, height: 448 };
        w.save.items = vec![ItemSlot::default(); 40];
        w.save.items[0] = ItemSlot { item: 32, count: 1, ..ItemSlot::default() };
        w.save.items[1] = ItemSlot { item: 160, count: 1, ..ItemSlot::default() };
        w.save.slots_used = 8;
        w.states.game_state = GameState::InventoryScreen;
        w.inventory.shown[0].slot = 0;
        w.inventory.shown[1] = inventory::Shown { slot: 1, place: [512, 64, 0], ..Default::default() };
        w.inventory.shown[inventory::EQUIPPED].slot = 1;
        assert!(handed(&w).is_none(), "opening");
        w.states.steps[1] = step::RING;
        let view = handed(&w).expect("the ring");
        assert_eq!((view.camera.distance, view.camera.screen, view.ambient), (1000.0, [320.0, 448.0], 0.25));
        let ids: Vec<u64> = view.shown.iter().map(|s| s.id.0 & 0xFFFF_FFFF).collect();
        assert_eq!(ids, [0, 1, EQUIPPED_ID | 1]);
        assert!(view.shown[1].lights[0].colour[0] < 1.0, "a ring item turned away from the front, dimmed");
        assert_eq!(view.shown[2].lights[0].colour, [1.0; 3], "the equipped weapon never dimmed");
    }
}
