// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! The characters' models by kind (decisions NOCAP, CHARS-DRAW, CHARROW): each kind's model library, animation file and
//! pictures read through the file queue, its meshes made once each of its pictures is in (named for the engine:
//! map/meshes.rs, one set per palette), its skeleton given the library's parts, numbered by their names, all shown;
//! its bones set up from its animation file (the bones the kind's characters share, as the game's one animation slot
//! per kind). A character is drawn with its kind's model right after its update: each shown part's bone brought up to
//! date (the game's world matrix rule) and the pose kept for the step's hand-over, which hands each character over as
//! its meshes on its bones, its fade and its palette.
//!
//! Who decided what: the parts, bones, fade and palette are the game's. The screen box from the bound points and the
//! fog box from Harry's place were the console's drawing (the renderer's fog and the depth buffer): their bones are
//! still brought up to date where the game did it, their screen places are gone.
//!
//! Facts: the translation's gfx/chara_model.rs:142-170 (the map's characters loaded), :244-277 (a model loaded once
//! per kind), :740-760 (a model set up once read: its materials with its kind's blend, its skeleton numbered and
//! shown), :762-800 (drawn: Harry's palette 0), actor/common.rs:330-336 (the bones set up), anim/skeleton.rs:276-349
//! (the points and parts).

use std::collections::HashMap;
use std::sync::Arc;

use engine::Services;
use engine::loads::{LoadId, Loads};
use engine::scene::{self, Id};

use super::{HARRY, NONE};
use crate::World;
use crate::anim::{self, Bones, Parts, Skeleton};
use crate::files::Queue;
use crate::map::meshes;
use crate::maths::Transform;
use crate::records::anims::Anim;
use crate::records::models::Models;
use crate::records::pictures3d::{self, Pictures3d};

/// A read through the file queue: none asked (or nothing to read), asked, or taken.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Read {
    #[default]
    None,
    Asked {
        number: u32,
        load: LoadId,
    },
    Taken,
}

impl Read {
    /// Asks the file queue for record `name`, made as a `T`.
    fn ask<T: engine::loads::FromRecord>(files: &mut Queue, loads: &mut Loads, name: &str) -> Read {
        let number = files.request::<T>(loads, name);
        match files.entries.back() {
            Some(e) if e.number == number => Read::Asked { number, load: e.load },
            _ => Read::Taken,
        }
    }

    /// The request number while asked.
    fn number(self) -> Option<u32> {
        match self {
            Read::Asked { number, .. } => Some(number),
            _ => None,
        }
    }

    /// The record once in (taken once; None while not in, or already taken).
    fn take<T: engine::loads::FromRecord>(&mut self, files: &Queue, loads: &mut Loads, what: &str) -> Option<Option<T>> {
        let Read::Asked { number, load } = *self else { return None };
        if !files.is_done(number) {
            return None;
        }
        *self = Read::Taken;
        let record = loads.take::<T>(load);
        if record.is_none() {
            eprintln!("[chars] {what}: no record");
        }
        Some(record)
    }
}

/// A picture of the characters': asked, in, or missing. (The engine loads it by its name for the meshes drawn with
/// it; the game reads it through its file queue, as the game's own loads go.)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Picture {
    Asked(Read),
    In,
    Missing,
}

/// The models loaded, one per kind, as many kinds as are loaded.
#[derive(Clone, Debug, Default)]
pub struct CharacterModels {
    pub kinds: Vec<KindModel>,
    /// The picture index's read and the index once in.
    index_read: Read,
    index: Option<Arc<Pictures3d>>,
    /// The characters' pictures, by name.
    pictures: HashMap<String, Picture>,
}

impl CharacterModels {
    /// Kind `kind`'s model.
    pub fn kind(&self, kind: i32) -> Option<&KindModel> {
        self.kinds.iter().find(|m| m.kind == kind)
    }

    pub fn kind_mut(&mut self, kind: i32) -> Option<&mut KindModel> {
        self.kinds.iter_mut().find(|m| m.kind == kind)
    }
}

/// One kind's model: its library's name (its meshes' names start with it), its library and animation file once in,
/// the pictures its library is drawn with, whether its meshes are made, its skeleton and the bones its characters
/// share.
#[derive(Clone, Debug, Default)]
pub struct KindModel {
    pub kind: i32,
    pub name: String,
    library_read: Read,
    anim_read: Read,
    pub library: Option<Arc<Models>>,
    pub anim_file: Option<Arc<Anim>>,
    pictures: Option<Vec<String>>,
    pub made: bool,
    pub skeleton: Skeleton,
    pub bones: Bones,
    /// Whether the rules made the whole model see-through (`set_see_through`): none as loaded (each primitive as its
    /// library holds it), see-through (every primitive blended by its kind's blend) or not (every primitive solid).
    pub see_through: Option<bool>,
    /// The blend number the rules gave its materials (`set_blend`, the game's 0 average, 1 add, 2 subtract, 3 add a
    /// quarter); none: its kind's own, as it is loaded.
    pub blend: Option<u8>,
}

/// A character drawn this step, as the hand-over hands it: its id, its kind's library, its palette and fade, each
/// shown part with the bone it is on, and its bones' world systems (rotation 4.12, place 1/256 metre) by the game's
/// bone numbers, as they were when it was drawn (a kind's characters share their bones).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DrawnCharacter {
    pub id: Id,
    pub library: String,
    pub palette: i32,
    pub fade: i16,
    /// How the whole model meets what is behind it (`see_through_blend`).
    pub blend: scene::Blend,
    /// The whole model made see-through or solid by the rules (`set_see_through`); none: as loaded.
    pub whole: Option<bool>,
    pub parts: Vec<(usize, u16)>,
    pub bones: Vec<Transform>,
    /// Parts drawn with a mesh made for them in place of their library's (a feature's: Cybil's torn back, on_back.rs).
    pub own_meshes: Vec<(usize, scene::MeshName)>,
    /// Meshes drawn with it on its bones besides its parts (a feature's: Harry's flashlight and radio, on_harry.rs).
    pub added: Vec<(scene::MeshName, u16)>,
    /// A rule placed it this step (`Character::placed`): handed over as a jump, drawn where it is between the steps.
    pub cut: bool,
}

/// The item in Harry's hand as drawn with him (gfx/chara_model.rs:505-528): its model's mesh (model 0 of its file's
/// library) and its hand bone's world system (rotation 4.12, place 1/256 metre) as it was when drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawnHeld {
    pub mesh: scene::MeshName,
    pub world: Transform,
}

/// The characters drawn this step (Harry among them) and the item in Harry's hand, and the tick they were drawn in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Drawn {
    pub tick: Option<u32>,
    pub list: Vec<DrawnCharacter>,
    pub held: Option<DrawnHeld>,
}

impl Drawn {
    /// Begun again in a new tick `tick`.
    fn begin(&mut self, tick: u32) {
        if self.tick != Some(tick) {
            self.tick = Some(tick);
            self.list.clear();
            self.held = None;
        }
    }

    /// `c` drawn in tick `tick`: the list begun again in a new tick; a character drawn again in the same tick takes its
    /// place.
    pub(super) fn add(&mut self, tick: u32, c: DrawnCharacter) {
        self.begin(tick);
        match self.list.iter_mut().find(|d| d.id == c.id) {
            Some(d) => *d = c,
            None => self.list.push(c),
        }
    }

    /// The characters drawn in tick `tick`.
    pub fn in_tick(&self, tick: u32) -> &[DrawnCharacter] {
        if self.tick == Some(tick) { &self.list } else { &[] }
    }

    /// Whether anything was drawn in tick `tick`: a character, or the item in Harry's hand (drawn with him whether or
    /// not his own model is).
    pub fn any_in_tick(&self, tick: u32) -> bool {
        self.tick == Some(tick) && (!self.list.is_empty() || self.held.is_some())
    }
}

/// A library's parts as its skeleton reads them.
pub(super) struct LibraryParts<'a>(pub(super) &'a Models);

impl Parts for LibraryParts<'_> {
    fn count(&self) -> usize {
        self.0.models.len()
    }
    fn draw_order(&self, place: usize) -> i32 {
        self.0.draw_order.get(place).map_or(-1, |&p| p as i32)
    }
    fn name(&self, part: usize) -> [u8; 2] {
        let name = self.0.models.get(part).map_or(&[][..], |m| m.name.as_bytes());
        [name.first().copied().unwrap_or(0), name.get(1).copied().unwrap_or(0)]
    }
}

/// Kind `kind`'s model asked for: its animation file, then its library, then its texture file's pictures (nothing when
/// the kind's model is loaded or asked already), as the game reads them. The last read's request number (None:
/// nothing read).
pub fn load_model(w: &mut World, s: &mut Services<'_>, kind: i32) -> Option<u32> {
    if kind == NONE || w.chars.models.kind(kind).is_some() {
        return None;
    }
    ask_model(w, s, kind, None)
}

/// Kind `kind`'s model asked for with animation file `animation` in place of the one in its entry of the table (the endings'
/// forms carry their own animations); the kind asked afresh if it is loaded with another.
pub fn load_model_with_animation(w: &mut World, s: &mut Services<'_>, kind: i32, animation: Option<i32>) -> Option<u32> {
    if kind == NONE {
        return None;
    }
    if animation.is_none() && w.chars.models.kind(kind).is_some() {
        return None;
    }
    w.chars.models.kinds.retain(|m| m.kind != kind);
    ask_model(w, s, kind, animation)
}

fn ask_model(w: &mut World, s: &mut Services<'_>, kind: i32, animation: Option<i32>) -> Option<u32> {
    let info = usize::try_from(kind).ok().and_then(|k| w.data.tables3d.characters.get(k));
    let (model_file, anim_file, texture_file) =
        info.map_or((-1, -1, -1), |i| (i.model_file as i32, animation.unwrap_or(i.animation_file as i32), i.texture_file as i32));
    let file = |n: i32| usize::try_from(n).ok().and_then(|n| w.data.files.get(n));
    let library_name = file(model_file).map(|f| format!("models/{}-{}", f.folder, f.name));
    let anim_name = file(anim_file).map(|f| format!("anims/{}", f.name));
    let mut m = KindModel { kind, see_through: loaded_solid(kind), ..KindModel::default() };
    // The animation file first, then the model, as the game reads them (Version 1's actor/common.rs:343-345).
    if let Some(name) = anim_name {
        m.anim_read = Read::ask::<Anim>(&mut w.files, s.loads, &name);
    }
    if let Some(name) = library_name {
        m.name = meshes::library_name(&name);
        m.library_read = Read::ask::<Models>(&mut w.files, s.loads, &name);
    }
    let mut last = m.library_read.number().or(m.anim_read.number());
    w.chars.models.kinds.push(m);
    // Its texture file with its model, as the game reads it (Version 1's gfx/chara_model.rs load_model): our pictures
    // made from it (a palette each), the first reading the file, the rest cut from it. Its library's picture list
    // finds them asked already.
    let World { chars, files, data, .. } = w;
    for record in data.records_of_file(texture_file).filter(|r| r.starts_with("pictures3d/")) {
        let name = &record["pictures3d/".len()..];
        if !chars.models.pictures.contains_key(name) {
            let read = Read::ask::<engine::assets::Picture>(files, s.loads, record);
            last = read.number().or(last);
            chars.models.pictures.insert(name.to_string(), Picture::Asked(read));
        }
    }
    last
}

/// The running map's characters' models asked for: each of its spawn groups' kinds (none: a group with no kind). The
/// last read's request number (gfx/chara_model.rs:142-170).
pub fn load_map_characters(w: &mut World, s: &mut Services<'_>) -> Option<u32> {
    let kinds = w.data.maps.map(&w.map.name).map(|m| m.group_kinds.clone()).unwrap_or_default();
    kinds.into_iter().filter_map(|k| load_model(w, s, k as i32)).last()
}

/// Every model but Harry's let go (the engine lets their meshes go once no step names them).
pub fn free_models(w: &mut World, _s: &mut Services<'_>) {
    w.chars.models.kinds.retain(|m| m.kind == HARRY);
}

/// Each model set up once its files are in: its animation file's bones set up; its library's skeleton made, numbered
/// by the parts' names, all shown; the picture index read once, each library's pictures asked once the index is in,
/// each picture taken once in, and a library's meshes made once each of its pictures is in.
pub fn finish_loads(w: &mut World, s: &mut Services<'_>) {
    let World { chars, files, .. } = w;
    let models = &mut chars.models;
    let loads = &mut *s.loads;
    let mut wants_index = false;
    for m in &mut models.kinds {
        if let Some(anim) = m.anim_read.take::<Anim>(files, loads, &format!("kind {}'s animation", m.kind)) {
            let anim = Arc::new(anim.unwrap_or_default());
            anim::init_bones(&anim, &mut m.bones);
            m.anim_file = Some(anim);
        }
        if let Some(library) = m.library_read.take::<Models>(files, loads, &format!("kind {}'s model", m.kind)) {
            let library = Arc::new(library.unwrap_or_default());
            let parts = LibraryParts(&library);
            m.skeleton.init(library.models.len());
            m.skeleton.assign_parts(&parts);
            m.skeleton.number_bones_by_name(&parts);
            m.skeleton.show_all(true);
            m.library = Some(library);
        }
        wants_index |= m.library.is_some() && !m.made;
    }
    if !wants_index {
        return;
    }
    if models.index_read == Read::None && models.index.is_none() {
        models.index_read = Read::ask::<Pictures3d>(files, loads, &format!("pictures3d/{}", pictures3d::INDEX));
    }
    if let Some(index) = models.index_read.take::<Pictures3d>(files, loads, "the picture index") {
        models.index = Some(Arc::new(index.unwrap_or_default()));
    }
    let Some(index) = models.index.clone() else { return };
    let CharacterModels { kinds, pictures, .. } = models;
    for m in kinds.iter_mut() {
        if let (Some(library), None) = (&m.library, &m.pictures) {
            let names = picture_names(library, &index);
            for name in &names {
                if !pictures.contains_key(name) {
                    pictures.insert(name.clone(), Picture::Asked(Read::ask::<engine::assets::Picture>(files, loads, &format!("pictures3d/{name}"))));
                }
            }
            m.pictures = Some(names);
        }
    }
    for (name, picture) in pictures.iter_mut() {
        if let Picture::Asked(read) = picture
            && let Some(record) = read.take::<engine::assets::Picture>(files, loads, &format!("picture {name}"))
        {
            *picture = if record.as_ref().is_some_and(pictures3d::is_in) { Picture::In } else { Picture::Missing };
        }
    }
    for m in kinds.iter_mut() {
        let (Some(_), Some(names), false) = (&m.library, &m.pictures, m.made) else { continue };
        if names.iter().any(|n| matches!(pictures.get(n), Some(Picture::Asked(_)) | None)) {
            continue;
        }
        m.made = true;
    }
}

/// The pictures a library's primitives are drawn with, each once, whole (a colour row is a layer): a model lit by its
/// normals in every palette its pictures' entries list, any other in palette 0.
pub(crate) fn picture_names(library: &Models, index: &Pictures3d) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for model in &library.models {
        let prims = || model.meshes.iter().flat_map(|m| &m.primitives);
        let entry = |prim: &crate::records::models::Primitive| {
            library.materials.get(prim.material? as usize).and_then(|m| index.of_material(&m.name))
        };
        let palettes = if model.drawing == crate::records::models::Drawing::LitByNormals {
            prims().filter_map(entry).map(|e| e.palettes).max().unwrap_or(0).max(1)
        } else {
            1
        };
        for palette in 0..palettes {
            for prim in prims() {
                if let Some(name) = meshes::picture_name(library, prim, index, palette)
                    && !names.contains(&name)
                {
                    names.push(name);
                }
            }
        }
    }
    names
}

/// The character in place `who` drawn with its kind's model, its fade and its model's palette (a signed byte), and as
/// a jump when a rule placed it since it was last drawn (the mark taken).
pub(super) fn draw(w: &mut World, who: usize) {
    let c = &mut w.chars.list[who];
    let placed = std::mem::take(&mut c.placed);
    let (kind, fade, palette, id) = (c.kind, c.fade, c.palette as i8 as i32, c.id);
    let World { chars, data, clock, .. } = w;
    let super::Chars { models, drawn, .. } = chars;
    let Some(m) = models.kind_mut(kind) else { return };
    let KindModel { made, name, skeleton, bones, see_through, blend, .. } = m;
    let id = Id::of(meshes::CHARACTER, id as u32 as u64);
    if let Some(mut c) = draw_model(data, *made, name, skeleton, bones, kind, fade, palette, id) {
        c.blend = see_through_blend(data, kind, *see_through, *blend);
        c.whole = *see_through;
        c.cut = placed;
        drawn.add(clock.ticks, c);
    }
}

/// Harry drawn with his model and his bones, dimmed by `fade` (4096ths), in palette 0 (gfx/chara_model.rs:762-800,
/// core/game_states.rs:156).
pub fn draw_harry(w: &mut World, s: &mut Services<'_>, fade: i16) {
    finish_loads(w, s);
    draw_held(w);
    let wearing = super::on_harry::wearing(w, s);
    let World { chars, data, harry: h, clock, .. } = w;
    let super::Chars { models, drawn, .. } = chars;
    let Some(m) = models.kind(HARRY) else { return };
    if let Some(mut c) = draw_model(data, m.made, &m.name, &m.skeleton, &mut h.bones, HARRY, fade, 0, Id::of(meshes::HARRY, 0)) {
        // What he wears (a feature: on_harry.rs): his parts made again for it, and its meshes on his bones.
        c.own_meshes.extend(wearing.own.into_iter().filter(|(part, _)| c.parts.iter().any(|(p, _)| p == part)));
        c.added = wearing.added;
        drawn.add(clock.ticks, c);
    }
}

/// The item in Harry's hand drawn, as the game draws it with him and before him (gfx/chara_model.rs:505-528, :748-752):
/// while he holds one and no script hid it (`harry::held_part`), model 0 of its model file on his hand bone's world
/// system brought up to date now (the phone's the left hand, the rest the right), whether or not his own model is drawn
/// this step, and whole: his fade dims only him. Nothing until his bones are set up. Its model is on the card before it
/// can be in his hand (`items::held::read_models`), so it is drawn in the very step it is taken in hand or shown.
fn draw_held(w: &mut World) {
    let held = crate::harry::held_part(w);
    let World { chars, data, harry: h, clock, .. } = w;
    chars.drawn.begin(clock.ticks);
    chars.drawn.held = None;
    let Some(part) = held else { return };
    let file = usize::try_from(part.model_file).ok().and_then(|n| data.files.get(n));
    let (Some(file), true) = (file, part.bone < h.bones.list.len()) else { return };
    let mesh = meshes::model_mesh(&format!("{}-{}", file.folder, file.name), 0, 0);
    chars.drawn.held = Some(DrawnHeld { mesh, world: bone_world(&mut h.bones, part.bone as i32) });
}

/// Kind `kind`'s model drawn on `bones` while its skeleton is drawn (nothing for kind none or a model whose meshes are
/// not made yet): the bones of its points and of its shown parts brought up to date in the game's order, and the pose
/// kept.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_model(
    data: &crate::GameData,
    made: bool,
    library: &str,
    skeleton: &Skeleton,
    bones: &mut Bones,
    kind: i32,
    fade: i16,
    palette: i32,
    id: Id,
) -> Option<DrawnCharacter> {
    if !made || kind == NONE || !skeleton.drawn {
        return None;
    }
    let info = usize::try_from(kind).ok().and_then(|k| data.tables3d.characters.get(k));
    for p in info.map_or(&[][..], |i| i.bound_points.as_slice()) {
        bone_world(bones, p.bone as i32);
    }
    let mut parts = Vec::new();
    for node in skeleton.shown() {
        let bone = node.bone as u8 as usize;
        bone_world(bones, bone as i32);
        parts.push((node.part as usize, bone as u16));
    }
    let count = parts.iter().map(|&(_, b)| b as usize + 1).max().unwrap_or(0);
    let pose = bones.list[..count].iter().map(|b| b.world).collect();
    Some(DrawnCharacter { id, library: library.to_string(), palette, fade, blend: scene::Blend::Opaque, whole: None, parts, bones: pose, own_meshes: Vec::new(), added: Vec::new(), cut: false })
}

/// Bone `bone`'s world matrix (the bones grown to hold it).
fn bone_world(bones: &mut Bones, bone: i32) -> Transform {
    let bone = usize::try_from(bone).unwrap_or(0);
    bones.fit(bone + 1);
    bones.world(bone)
}

/// The characters drawn this step handed over: the item in Harry's hand drawn this step first, a model on his hand,
/// lit as the game lights its models (Version 1 links it before Harry himself: gfx/chara_model.rs `draw`); then each
/// character in the order drawn, its parts' meshes (its kind's library's, in its palette) on its bones and its fade
/// (the game's dimming toward black: none at 0, whole at 4096).
pub fn hand_over(w: &World, s: &mut Services<'_>) {
    if let Some(held) = w.chars.drawn.held.as_ref().filter(|_| w.chars.drawn.tick == Some(w.clock.ticks)) {
        s.scene.hand_model(scene::Model {
            id: Id::of(meshes::HELD, 0),
            mesh: held.mesh.clone(),
            world: scene::Transform::from_256ths(held.world.rotation, held.world.translation),
            // (Part of Harry's drawing, as Version 1 draws it inside his: Steady 3D's Moving Only.)
            look: scene::Look { with_character: true, ..Default::default() },
            cut: false,
        });
    }
    for d in w.chars.drawn.in_tick(w.clock.ticks) {
        let meshes = d
            .parts
            .iter()
            .map(|&(part, bone)| {
                let own = d.own_meshes.iter().find(|(p, _)| *p == part).map(|(_, m)| m.clone());
                scene::Part { mesh: own.unwrap_or_else(|| meshes::model_mesh(&d.library, part, d.palette)), bone }
            })
            .chain(d.added.iter().map(|(mesh, bone)| scene::Part { mesh: mesh.clone(), bone: *bone }))
            .collect();
        s.scene.hand_character(scene::Character {
            id: d.id,
            meshes,
            bones: d.bones.iter().map(|b| scene::Transform::from_256ths(b.rotation, b.translation)).collect(),
            look: scene::Look {
                blend: d.blend,
                fade: scene::fraction_from_q12(4096 - d.fade as i32),
                dither: false,
                whole: d.whole,
                light: None,
                with_character: true,
                kept_seen: false,
            },
            cut: d.cut,
        });
    }
}

/// Kind `kind`'s whole model made see-through (`on`: every primitive blended by its kind's blend, every colour of its
/// pictures blended) or solid (every primitive and colour, those its library marks see-through too), as the rules ask
/// (the translation's gfx/chara_model.rs:103-124, gfx/material.rs:133-155); nothing for a kind not loaded. It holds until the model is let go.
pub fn set_see_through(w: &mut World, kind: i32, on: bool) {
    if let Some(m) = w.chars.models.kind_mut(kind) {
        m.see_through = Some(on);
    }
}

/// Kind `kind`'s materials given blend `blend` (the game's number, 0 average, 1 add, 2 subtract, 3 add a quarter) in
/// place of its kind's, as the rules ask (Version 1's gfx/chara_model.rs `set_materials`: map7_s03's good ending, step
/// 19, makes the bloody Incubator's average); nothing for a kind not loaded. It holds until the model is let go.
pub fn set_blend(w: &mut World, kind: i32, blend: u8) {
    if let Some(m) = w.chars.models.kind_mut(kind) {
        m.blend = Some(blend);
    }
}

/// Kind `kind`'s model as it is loaded: the Larval Stalker's made solid by the game's own rule (`set_see_through` off:
/// every primitive and colour solid), the owner's choice (Nov 15, 10:15 pm: the 1998 demo discs drew it solid; the
/// released game draws it as a see-through shadow, every face subtracting). Its behaviour is the game's; only its
/// drawing changes. Every other kind as its library holds it.
fn loaded_solid(kind: i32) -> Option<bool> {
    (kind == crate::combat::kind::LARVAL_STALKER).then_some(false)
}

/// How kind `kind`'s model meets what is behind it: its see-through primitives (as loaded, those its library marks;
/// made see-through, every one) blend by its own kind's blend (the game's number, 0 average, 1 add, 2 subtract, 3 add
/// a quarter); made solid, none does. Version 1 gives every material of a kind's model its own kind's blend as the
/// model is set up (gfx/chara_model.rs `finish_loading`, gfx/material.rs `apply_image`), so two kinds of one library
/// each blend by their own (the Incubator, kind 36, adds; its library's first kind, 23, would average); `given`: the
/// blend the rules gave its materials in place of its kind's (`set_blend`).
fn see_through_blend(data: &crate::GameData, kind: i32, see_through: Option<bool>, given: Option<u8>) -> scene::Blend {
    if see_through == Some(false) {
        return scene::Blend::Opaque;
    }
    let own = || usize::try_from(kind).ok().and_then(|k| data.tables3d.characters.get(k)).map_or(0, |i| i.blend);
    let blend = given.unwrap_or_else(own);
    match blend & 3 {
        0 => scene::Blend::Average,
        1 => scene::Blend::Add,
        2 => scene::Blend::Subtract,
        _ => scene::Blend::AddQuarter,
    }
}

// ---- Mesh swaps: a character's parts shown by its state (the translation's gfx/chara_model.rs:140-330) --------------

/// A mesh swap's status: its variant (bits 0-3: which of its alternative parts show) and its swappable part (bits 4-7).
const fn variant(status: i32) -> i32 {
    status & 0xF
}
const fn swappable(status: i32) -> i32 {
    status & 0xF0
}

/// The story characters' part lists (node numbers, `END` ends a list, `RUN` gives every number up to the next), as the
/// game's data holds them: Cybil's (her kinds' and the ending's) and Monster Cybil's two pairs, Dahlia's three variants
/// and the parts they hide, Kaufmann's four variants and three swappable parts and the parts each hides
/// (the game's data at the translation's addresses, gfx/chara_model.rs:203-330, read from the player's disc).
/// The game keeps a list in a word or two; here each is its own.
mod parts {
    use crate::anim::skeleton::{END, RUN};

    pub const SPLIT_HEAD_VARIANTS: [&[i8]; 2] = [&[26, RUN, 34, END], &[17, RUN, 25, END]];
    pub const NONE_PARTS: [&[i8]; 2] = [&[END], &[END]];
    pub const CYBIL_VARIANTS: [&[i8]; 2] = [&[20, END], &[20, 21, END]];
    pub const CYBIL_SWAPPABLES: [&[i8]; 2] = [&[18, END], &[18, 19, END]];
    pub const MONSTER_CYBIL_VARIANTS: [&[i8]; 2] = [&[2, END], &[3, END]];
    pub const MONSTER_CYBIL_SWAPPABLES: [&[i8]; 2] = [&[0, END], &[0, 1, END]];
    pub const DAHLIA_ALL: &[i8] = &[0, RUN, 3, END];
    pub const DAHLIA_VARIANTS: [&[i8]; 3] = [&[0, END], &[1, 2, END], &[3, END]];
    pub const KAUFMANN_ALL: &[i8] = &[3, 4, 5, 6, END];
    pub const KAUFMANN_VARIANTS: [&[i8]; 4] = [&[3, END], &[4, END], &[4, 5, END], &[3, 6, END]];
    pub const KAUFMANN_SWAPPABLES_ALL: &[i8] = &[0, 1, 2, END];
    pub const KAUFMANN_SWAPPABLES: [&[i8]; 3] = [&[0, END], &[1, END], &[1, 2, END]];
}

/// Kind `kind`'s parts shown by mesh swap status `status` (gfx/chara_model.rs:155-170, for the story
/// characters: Cybil and the ending's Cybil, Monster Cybil, Dahlia and the ending's, Kaufmann and the ending's); nothing
/// for a kind not loaded or another kind (Harry's swap is his, the grey child's and the later enemies' theirs).
pub fn swap_meshes(w: &mut World, kind: i32, status: i32) {
    use super::npc::{CYBIL, DAHLIA, ENDING_CYBIL, ENDING_DAHLIA, ENDING_KAUFMANN, KAUFMANN, MONSTER_CYBIL, SPLIT_HEAD};
    let Some(skeleton) = w.chars.models.kind_mut(kind).map(|m| &mut m.skeleton) else { return };
    match kind {
        SPLIT_HEAD => swap_pairs(skeleton, status & 3, parts::SPLIT_HEAD_VARIANTS, parts::NONE_PARTS),
        CYBIL | ENDING_CYBIL => swap_pairs(skeleton, status, parts::CYBIL_VARIANTS, parts::CYBIL_SWAPPABLES),
        MONSTER_CYBIL => swap_pairs(skeleton, status, parts::MONSTER_CYBIL_VARIANTS, parts::MONSTER_CYBIL_SWAPPABLES),
        DAHLIA | ENDING_DAHLIA => swap_among(skeleton, variant(status), parts::DAHLIA_ALL, &parts::DAHLIA_VARIANTS),
        KAUFMANN | ENDING_KAUFMANN => {
            swap_among(skeleton, variant(status), parts::KAUFMANN_ALL, &parts::KAUFMANN_VARIANTS);
            swap_among(skeleton, swappable(status) >> 4, parts::KAUFMANN_SWAPPABLES_ALL, &parts::KAUFMANN_SWAPPABLES);
        }
        _ => {}
    }
}

/// Variant 1 shows `variants[0]` (hiding `variants[1]` first), variant 2 the other way round; the swappable part (1 or
/// 2 in bits 4-7) the same with `swappables` (gfx/chara_model.rs:208-237).
fn swap_pairs(skeleton: &mut Skeleton, status: i32, variants: [&[i8]; 2], swappables: [&[i8]; 2]) {
    for (which, lists) in [(variant(status), variants), (swappable(status) >> 4, swappables)] {
        match which {
            1 => {
                skeleton.show_parts(lists[1], false);
                skeleton.show_parts(lists[0], true);
            }
            2 => {
                skeleton.show_parts(lists[0], false);
                skeleton.show_parts(lists[1], true);
            }
            _ => {}
        }
    }
}

/// Choice `which` (none at 0): the parts of `all` hidden, then the choice's own shown (a choice past the lists shows
/// none).
fn swap_among(skeleton: &mut Skeleton, which: i32, all: &[i8], lists: &[&[i8]]) {
    if which == 0 {
        return;
    }
    skeleton.show_parts(all, false);
    if let Some(list) = usize::try_from(which - 1).ok().and_then(|i| lists.get(i)) {
        skeleton.show_parts(list, true);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeSet;
    use std::path::Path;
    use std::rc::Rc;
    use std::time::Duration;

    use super::*;
    use crate::chars::testing::{data, with_services, world};
    use crate::chars::{CHERYL, Character};
    use crate::records::models::{Corner, Drawing, Material, Mesh, Model, Primitive};
    use crate::records::pictures3d::Entry;

    const ONE: [[i32; 3]; 3] = [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]];

    /// A kind's model of one lit part (bone 0) whose picture holds two palettes, its meshes made; its skeleton numbered
    /// and shown; its root bone 1000 in front of the camera.
    fn kind_model(kind: i32, name: &str) -> KindModel {
        let corner = |x, y| Corner { x, y, z: 0 };
        let mesh = Mesh {
            corners: vec![corner(-32, -32), corner(32, -32), corner(-32, 32), corner(32, 32)],
            primitives: vec![Primitive { corners: [0, 1, 2, 3], material: Some(0), ..Primitive::default() }],
            ..Mesh::default()
        };
        let library = Arc::new(Models {
            materials: vec![Material { name: "M".into() }],
            models: vec![Model { name: "00HIP___".into(), drawing: Drawing::LitByNormals, meshes: vec![mesh], ..Model::default() }],
            draw_order: crate::records::chunks::Numbers(vec![0]),
        });
        let index = Pictures3d { pictures: vec![Entry { name: "m".into(), material: "M".into(), rows: 16, palettes: 2 }] };
        assert_eq!(picture_names(&library, &index), ["m", "m.p1"]);
        let parts = LibraryParts(&library);
        let mut m = KindModel { kind, name: name.into(), library: Some(Arc::clone(&library)), made: true, ..KindModel::default() };
        m.skeleton.init(1);
        m.skeleton.assign_parts(&parts);
        m.skeleton.number_bones_by_name(&parts);
        m.skeleton.show_all(true);
        m.bones.fit(1);
        m.bones.list[0].local = Transform { rotation: ONE, translation: [0, 0, 1000] };
        m
    }

    /// The step's characters handed over.
    fn handed(w: &World) -> Vec<scene::Character> {
        with_services(Path::new("/nonexistent"), |s| {
            hand_over(w, s);
            s.scene.characters.clone()
        })
    }

    /// Decision CHARROW: Harry is handed over in palette 0 and Cheryl in her model's (0), each with palette 0's meshes;
    /// a character of palette 1 with palette 1's. Each on its bone (the root, 1000/256 m ahead), whole (fade 0), by its
    /// id: Harry's own, a character's the game's id for it.
    #[test]
    fn harry_and_cheryl_in_palette_0() {
        let mut w = world(data());
        with_services(Path::new("/nonexistent"), |s| {
            let harry = kind_model(HARRY, "CHARA-HERO");
            w.harry.bones = harry.bones.clone();
            let cheryl = kind_model(CHERYL, "CHARA-CHERYL");
            w.chars.models.kinds = vec![harry, cheryl];
            draw_harry(&mut w, s, 0);
        });
        let root = scene::Transform::from_256ths(ONE, [0, 0, 1000]);
        let one = handed(&w);
        assert_eq!(one.len(), 1);
        assert_eq!((one[0].id, one[0].meshes.clone()), (Id::of(meshes::HARRY, 0), vec![scene::Part { mesh: "meshes/CHARA-HERO.0".into(), bone: 0 }]));
        assert_eq!((one[0].bones.clone(), one[0].look), (vec![root], scene::Look { with_character: true, ..Default::default() }));
        w.chars.list = vec![Character { id: 7, kind: CHERYL, used: true, ..Character::default() }];
        for (palette, want) in [(0, "meshes/CHARA-CHERYL.0"), (1, "meshes/CHARA-CHERYL.0.p1")] {
            w.chars.list[0].palette = palette;
            draw(&mut w, 0);
            let all = handed(&w);
            let c = all.iter().find(|c| c.id == Id::of(meshes::CHARACTER, 7)).expect("Cheryl handed over");
            assert_eq!(c.meshes[0].mesh.as_str(), want, "palette {palette}");
            assert_eq!(all.len(), 2, "Harry and Cheryl once each");
        }
    }

    /// The item in Harry's hand is drawn with him: the knife (its file ITEM/KNIFE) as model 0 of its library on his
    /// right hand's bone (10), whole whatever his fade, his own model drawn or not; the phone on his left hand's (6);
    /// nothing hidden by a script, with nothing in hand, or in a later tick than the one drawn in.
    #[test]
    fn the_held_item_on_his_hand() {
        let mut d = data();
        d.files = vec![crate::data::FileInfo::default(); 1500];
        d.files[1498] = crate::data::FileInfo { folder: "ITEM".into(), name: "KNIFE".into(), ..Default::default() };
        d.files[1499] = crate::data::FileInfo { folder: "ITEM".into(), name: "PHONE".into(), ..Default::default() };
        let mut w = world(d);
        w.harry.bones.fit(11);
        for (bone, z) in [(6, 300), (10, 700)] {
            w.harry.bones.list[bone].local = Transform { rotation: ONE, translation: [0, 0, z] };
        }
        let models = |w: &mut World| {
            with_services(Path::new("/nonexistent"), |s| {
                draw_harry(w, s, 2048);
                hand_over(w, s);
                s.scene.models.iter().map(|m| (m.id, m.mesh.as_str().to_string(), m.world.translation, m.look)).collect::<Vec<_>>()
            })
        };
        assert!(models(&mut w).is_empty(), "nothing in hand");
        crate::items::held::hold(&mut w.items, 128);
        let id = Id::of(meshes::HELD, 0);
        let at = |z: i32| scene::place_from_256ths([0, 0, z]);
        let held = scene::Look { with_character: true, ..Default::default() };
        assert_eq!(models(&mut w), [(id, "meshes/ITEM-KNIFE.0".to_string(), at(700), held)]);
        crate::items::held::show(&mut w, false);
        assert!(models(&mut w).is_empty(), "hidden");
        crate::items::held::show(&mut w, true);
        crate::items::held::hold(&mut w.items, 164);
        let phone = &models(&mut w)[0];
        assert_eq!((phone.1.as_str(), phone.2), ("meshes/ITEM-PHONE.0", at(300)));
        w.clock.ticks += 1;
        let later = with_services(Path::new("/nonexistent"), |s| {
            hand_over(&w, s);
            s.scene.models.len()
        });
        assert_eq!(later, 0, "only in its tick");
    }

    /// The card as the drawing's reader keeps it: a record asked is on it from the next step boundary on, for good.
    #[derive(Clone, Default)]
    struct Card(Rc<RefCell<(BTreeSet<String>, BTreeSet<String>)>>);

    impl engine::loads::Drawing for Card {
        fn ask(&self, name: &str) {
            self.0.borrow_mut().0.insert(name.to_string());
        }
        fn made(&self, _: &str, _: Vec<u8>) {}
        fn settle(&self, _: Duration) -> usize {
            let (asked, on) = &mut *self.0.borrow_mut();
            on.append(asked);
            0
        }
    }

    /// Whatever comes into Harry's hand is drawn in that very step, the first time and every time after, and is on the
    /// card by then: never a step with the hand empty (each change once read its model again, 1.5.1's first form), never
    /// an item named before it is read (1.5: a picture or more without it).
    #[test]
    fn an_item_is_in_hand_the_step_it_is_taken_and_read_before() {
        use crate::items::held::{HELD_ITEMS, NOTHING, hold, show};
        let mut d = data();
        d.files = vec![crate::data::FileInfo::default(); 1505];
        for (item, _, model) in HELD_ITEMS {
            d.files[model as usize] = crate::data::FileInfo { folder: "ITEM".into(), name: format!("MODEL{item}"), ..Default::default() };
        }
        let mut w = world(d);
        let card = Card::default();
        with_services(Path::new("/nonexistent"), |s| {
            s.loads.draw_with(Box::new(card.clone()));
            crate::map::init_world(&mut w, s);
            w.harry.bones.fit(11);
            let mut in_hand = |w: &mut World, s: &mut Services<'_>, item: i32, want: bool| {
                s.loads.settle();
                w.clock.ticks += 1;
                draw_harry(w, s, 0);
                let mesh = w.chars.drawn.held.as_ref().map(|h| h.mesh.as_str().to_string());
                assert_eq!(mesh, want.then(|| format!("meshes/ITEM-MODEL{item}.0")), "item {item} the step it is taken");
                assert!(mesh.is_none_or(|m| card.0.borrow().1.contains(&m)), "item {item} read before it is drawn");
            };
            for _ in 0..2 {
                for (item, _, _) in HELD_ITEMS {
                    hold(&mut w.items, item);
                    in_hand(&mut w, s, item, true);
                }
            }
            show(&mut w, false);
            in_hand(&mut w, s, NOTHING, false);
            hold(&mut w.items, 160);
            show(&mut w, true);
            in_hand(&mut w, s, 160, true);
        });
    }

    /// Nothing handed over for a model whose meshes are not made, nor in a later tick than the one drawn in; the
    /// fade dims (2048: half whole).
    #[test]
    fn drawn_once_made_and_in_its_tick() {
        let mut w = world(data());
        let mut harry = kind_model(HARRY, "CHARA-HERO");
        harry.made = false;
        w.harry.bones = harry.bones.clone();
        w.chars.models.kinds = vec![harry];
        with_services(Path::new("/nonexistent"), |s| draw_harry(&mut w, s, 2048));
        assert!(handed(&w).is_empty());
        w.chars.models.kinds[0].made = true;
        with_services(Path::new("/nonexistent"), |s| draw_harry(&mut w, s, 2048));
        assert_eq!(handed(&w)[0].look.fade, 0.5);
        w.clock.ticks += 1;
        assert!(handed(&w).is_empty());
    }

    /// A kind's model blends by its table's blend (here 1: add): as loaded (its library's see-through primitives) and
    /// made see-through (every one); made solid, it is handed over solid. A kind not loaded is left alone.
    #[test]
    fn see_through_by_the_rules() {
        let mut d = data();
        d.tables3d.characters = vec![Default::default(); 40];
        d.tables3d.characters[CHERYL as usize].blend = 5;
        let mut w = world(d);
        w.chars.models.kinds = vec![kind_model(CHERYL, "CHARA-CHERYL")];
        w.chars.list = vec![Character { id: 7, kind: CHERYL, used: true, ..Character::default() }];
        let blend = |w: &mut World| {
            draw(w, 0);
            handed(w)[0].look.blend
        };
        assert_eq!((blend(&mut w), handed(&w)[0].look.whole), (scene::Blend::Add, None));
        set_see_through(&mut w, CHERYL, true);
        assert_eq!(blend(&mut w), scene::Blend::Add);
        // The rules give its materials another blend (here 0: average) in place of its kind's.
        set_blend(&mut w, CHERYL, 0);
        assert_eq!(blend(&mut w), scene::Blend::Average);
        set_see_through(&mut w, CHERYL, false);
        assert_eq!((blend(&mut w), w.chars.models.kinds[0].see_through), (scene::Blend::Opaque, Some(false)));
        set_see_through(&mut w, 30, true);
        assert_eq!(w.chars.models.kinds.len(), 1);
    }

    /// The Larval Stalker's model is loaded made solid (the owner's choice); every other kind as its library holds it.
    #[test]
    fn the_larval_stalker_is_loaded_solid() {
        assert_eq!(loaded_solid(crate::combat::kind::LARVAL_STALKER), Some(false));
        assert_eq!(loaded_solid(crate::combat::kind::STALKER), None);
        assert_eq!(loaded_solid(CHERYL), None);
    }

    /// The story characters' mesh swaps on their kinds' skeletons: Cybil's pairs, Dahlia's variants among her parts 0-3,
    /// Kaufmann's variants among 3-6 and his swappable parts among 0-2; another kind's status changes nothing.
    #[test]
    fn story_mesh_swaps() {
        use crate::chars::npc::{CYBIL, DAHLIA, KAUFMANN};
        let mut w = world(data());
        for kind in [CYBIL, DAHLIA, KAUFMANN, CHERYL] {
            let mut m = KindModel { kind, ..KindModel::default() };
            m.skeleton.init(24);
            w.chars.models.kinds.push(m);
        }
        let shown = |w: &World, kind: i32| -> Vec<usize> {
            let s = &w.chars.models.kind(kind).unwrap().skeleton;
            (0..24).filter(|&n| !s.nodes[n].hidden).collect()
        };
        let all: Vec<usize> = (0..24).collect();
        swap_meshes(&mut w, CYBIL, 0x22);
        assert_eq!(shown(&w, CYBIL), all);
        swap_meshes(&mut w, CYBIL, 0x11);
        assert_eq!(shown(&w, CYBIL), all.iter().copied().filter(|&n| n != 19 && n != 21).collect::<Vec<_>>());
        swap_meshes(&mut w, DAHLIA, 2);
        assert_eq!(shown(&w, DAHLIA), all.iter().copied().filter(|&n| n == 1 || n == 2 || n > 3).collect::<Vec<_>>());
        swap_meshes(&mut w, KAUFMANN, 0x34);
        let kaufmann: Vec<usize> = all.iter().copied().filter(|&n| !matches!(n, 0 | 4 | 5)).collect();
        assert_eq!(shown(&w, KAUFMANN), kaufmann);
        swap_meshes(&mut w, CHERYL, 0x11);
        assert_eq!(shown(&w, CHERYL), all);
    }
}
