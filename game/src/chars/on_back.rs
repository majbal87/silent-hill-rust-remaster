// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! A feature, not the game's rule (the owner's word, Nov 14, 2026, his design saved in SH Studio Nov 15): possessed
//! Cybil carries the parasite coming out of her torn back; once she is saved her back stays torn, the creature gone, a
//! little blood on her skin, "from there to the end of the game". The original only paints the parasite on her shirt
//! as a red patch (her picture's colour row 10 on faces of her chest part); the creature is its own model (CHARA/ICU,
//! kind 43), drawn by the game only once it has left her.
//!
//! The look is the owner's, as he designed it in SH Studio (its Characters page, Cybil possessed; torn.rs has its
//! rules): the creature's depth in her skin, how torn her shirt is, its place, angle, turn and size; the wound fitted to
//! the creature's outline through its writhing and a lip of her skin round it. The design is read from the settings
//! file at the start (`cybil.depth`, `cybil.torn`, `cybil.up`, `cybil.across`, `cybil.angle`,
//! `cybil.turn`, `cybil.size`, as SH Studio's cybil.txt names them), each his saved value unless set.
//!
//! Where it shows:
//! - Monster Cybil (kind 24, CHARA/MSB), wherever she is drawn (the park, before the fight, the fight, the scene after
//!   it): her torn back with the wound, and the creature in it, its own animation (the park's `parasite` table,
//!   animation 1) on bones of its own, its root on her chest bone each step, so it moves with her. Once it has come
//!   out of her (the game's own parasite out, after the flag that Harry is saving her, 462), her back as saved.
//! - Cybil (26) and Cybil of the endings (27), both CHARA/SIBYL, once she is saved (the story flag 449, set as the
//!   scene after the fight ends): her back as saved, in every scene and ending she is drawn in from then on.
//!
//! How: the game's own records, read once for this alone (straight from the loads, never through the game's file
//! queue, so no load of the game's waits for it and none of its timing moves): her chest part's mesh and her picture,
//! the creature's library, meshes and animation, and Monster Cybil's animation (her standing pose, keyframe 24, places
//! her back's corners on her chest bone as SH Studio does). From them the torn back's picture and her chest part's
//! mesh on it are made, once a look, and handed to the drawing as records made in memory (engine::loads `hand_made`);
//! her chest part is drawn with that mesh. The creature is drawn with meshes of its own whose normals are lengthened by
//! its size, so the game's light on it is as at its own size. Nothing of the game's rules changes: her moves, hits, the
//! fight's and the scenes' timing stay the game's.

mod torn;

use std::sync::Arc;

use engine::Services;
use engine::assets::{Mesh, Picture};
use engine::loads::LoadId;
use engine::scene::{Id, MeshName};

use super::models::{self, LibraryParts};
use super::npc::{self, CYBIL, ENDING_CYBIL, MONSTER_CYBIL};
use crate::World;
use crate::anim::{self, Bones, ModelAnim, Pose, Skeleton};
use crate::map::meshes;
use crate::maths;
use crate::records::anims::Anim;
use crate::records::models::Models;
use torn::{Back, Design, Frame, Look, V3, Wound};

/// The parasite's kind, the animation it plays (1, in its place's `parasite` table) and her chest's bone and part.
const PARASITE: i32 = 43;
const ANIMATION: i32 = 1;
const TABLE: &str = "parasite";
/// The creature's keyframes in that table (0 to 19, its writhing), where the wound in her back is fitted to: known in
/// every place, also where the table is not (the endings).
const CREATURE_FIRST: i32 = 0;
const CREATURE_LAST: i32 = 19;
const CHEST: usize = 1;
const CHEST_PART: &str = "01CHEST_";
/// Her forearm's part (her skin's colour) and her standing keyframe in Monster Cybil's animation (SH Studio's).
const FOREARM_PART: &str = "05LZEN";
const STANDING: i32 = 24;

/// The flag set as Harry begins to save her (map6_s04's 462: the smoke rises from her back), and the flag that she is
/// saved (449).
const SAVING_HER: i32 = 462;
const SAVED_HER: i32 = 449;

/// The creature's own meshes (its normals lengthened by its size) under this library name.
const CREATURE_LIBRARY: &str = "made-cybil-parasite";

/// A record read for this alone: asked, then taken once in (Harry's things too: on_harry.rs).
#[derive(Clone, Debug, Default)]
pub(super) enum Read<T> {
    #[default]
    Not,
    Asked(LoadId),
    In(Arc<T>),
    Missing,
}

impl<T: engine::loads::FromRecord> Read<T> {
    /// Asked (once), and taken once in.
    pub(super) fn get(&mut self, s: &mut Services<'_>, name: &str) -> Option<Arc<T>> {
        match self {
            Read::Not => *self = Read::Asked(s.loads.request::<T>(name)),
            Read::Asked(id) if s.loads.is_done(*id) => {
                *self = s.loads.take::<T>(*id).map_or_else(
                    || {
                        eprintln!("[made from the disc] {name}: not read: the game's own look is kept");
                        Read::Missing
                    },
                    |r| Read::In(Arc::new(r)),
                );
            }
            _ => {}
        }
        match self {
            Read::In(r) => Some(r.clone()),
            _ => None,
        }
    }
}

/// Her back made for one of her libraries: its chest part, the records it is made from, and the chest's mesh made
/// for each look (none: not made yet).
#[derive(Clone, Debug, Default)]
struct Her {
    library: String,
    chest: usize,
    forearm: Option<usize>,
    chest_mesh: Read<Mesh>,
    forearm_mesh: Read<Mesh>,
    picture: Read<Picture>,
    made: Vec<(Look, MeshName)>,
}

/// The parasite on her back and her torn back: the design, the records read, what is made, the creature's skeleton,
/// bones and animation, and whether it has come out of her.
#[derive(Clone, Debug, Default)]
pub struct OnBack {
    design: Option<Design>,
    asked: bool,
    library_read: Option<LoadId>,
    anim_read: Option<LoadId>,
    library: Option<Arc<Models>>,
    anim_file: Option<Arc<Anim>>,
    creature_meshes: Vec<Read<Mesh>>,
    /// The creature's meshes made (its own drawn from here on).
    creature_made: bool,
    standing: Read<Anim>,
    hers: Vec<Her>,
    skeleton: Skeleton,
    bones: Bones,
    anim: ModelAnim,
    left: bool,
    /// The time the design was read: 0 at the start, one more at each new save (`saved_again`), in the made records'
    /// names so a new save's records are new ones.
    round: u32,
    /// Her libraries found with no chest part (said once).
    no_chest: Vec<String>,
}

impl OnBack {
    /// SH Studio saved the design again while the game runs: read again from the settings, her back and the creature
    /// made again at the next draw (Version 1's rule for SH Studio's files: a new save taken while the game runs).
    pub fn saved_again(&mut self) {
        self.round += 1;
        self.design = None;
        self.creature_made = false;
        self.hers.iter_mut().for_each(|h| h.made.clear());
    }

    /// The creature's made library's name (its meshes `meshes/<name>.<part>`).
    fn creature_library(&self) -> String {
        if self.round == 0 { CREATURE_LIBRARY.to_string() } else { format!("{CREATURE_LIBRARY}-r{}", self.round) }
    }
}

/// The looks kind `kind` is drawn in: Monster Cybil both, Cybil saved.
fn looks_of(kind: i32) -> &'static [Look] {
    match kind {
        MONSTER_CYBIL => &[Look::Possessed, Look::Saved],
        CYBIL | ENDING_CYBIL => &[Look::Saved],
        _ => &[],
    }
}

/// Kind `kind`'s file `file` (its model or its animation file) as a record's name.
fn file_name(w: &World, kind: i32, model: bool) -> Option<(String, String)> {
    let info = usize::try_from(kind).ok().and_then(|k| w.data.tables3d.characters.get(k))?;
    let n = if model { info.model_file } else { info.animation_file };
    let f = usize::try_from(n).ok().and_then(|n| w.data.files.get(n))?;
    Some((f.folder.clone(), f.name.clone()))
}

/// Each step: once one of Cybil's kinds is asked for (Cybil only once she is saved), the records her back and the
/// creature are made from asked (once); once in, her back made for each look she is drawn in, and the creature's own
/// meshes, and handed to the drawing.
pub(super) fn load(w: &mut World, s: &mut Services<'_>) {
    let saved = crate::events::story_flag(w, SAVED_HER);
    let wanted: Vec<(i32, String, Arc<Models>)> = [MONSTER_CYBIL, CYBIL, ENDING_CYBIL]
        .into_iter()
        .filter(|&k| k == MONSTER_CYBIL || saved)
        .filter_map(|k| w.chars.models.kind(k).and_then(|m| Some((k, m.name.clone(), m.library.clone()?))))
        .collect();
    if wanted.is_empty() {
        return;
    }
    let design = *w.chars.on_back.design.get_or_insert_with(|| Design::from_settings(|k| s.settings.get(k).map(str::to_string)));
    let standing_name = file_name(w, MONSTER_CYBIL, false).map(|(_, n)| format!("anims/{n}"));
    let creature_files = (file_name(w, PARASITE, true), file_name(w, PARASITE, false));
    let o = &mut w.chars.on_back;
    if !o.asked {
        o.asked = true;
        if let Some((_, name)) = &creature_files.1 {
            o.anim_read = Some(s.loads.request::<Anim>(&format!("anims/{name}")));
        }
        if let Some((folder, name)) = &creature_files.0 {
            let record = format!("models/{folder}-{name}");
            o.library_read = Some(s.loads.request::<Models>(&record));
        }
    }
    if let Some(id) = o.anim_read.filter(|&id| s.loads.is_done(id)) {
        o.anim_read = None;
        if let Some(file) = s.loads.take::<Anim>(id) {
            anim::init_bones(&file, &mut o.bones);
            o.anim_file = Some(Arc::new(file));
        } else {
            eprintln!("[cybil's back] the parasite's animation: not read: her back and the creature stay the game's");
        }
    }
    if let Some(id) = o.library_read.filter(|&id| s.loads.is_done(id)) {
        o.library_read = None;
        let library = s.loads.take::<Models>(id);
        if library.is_none() {
            eprintln!("[cybil's back] the parasite's model: not read: her back and the creature stay the game's");
        }
        if let Some(library) = library {
            let parts = LibraryParts(&library);
            o.skeleton.init(library.models.len());
            o.skeleton.assign_parts(&parts);
            o.skeleton.number_bones_by_name(&parts);
            o.skeleton.show_all(true);
            o.creature_meshes = vec![Read::Not; library.models.len()];
            o.library = Some(Arc::new(library));
        }
    }
    let creature_library = creature_files.0.as_ref().map(|(f, n)| format!("{f}-{n}")).unwrap_or_default();
    let mut creature: Vec<Option<Arc<Mesh>>> = Vec::new();
    for (i, r) in o.creature_meshes.iter_mut().enumerate() {
        creature.push(r.get(s, &format!("meshes/{creature_library}.{i}")));
    }
    let standing = standing_name.and_then(|n| o.standing.get(s, &n));
    let (round, made_library) = (o.round, o.creature_library());
    for (kind, library, models) in wanted {
        let at = match o.hers.iter().position(|h| h.library == library) {
            Some(at) => at,
            None => {
                let Some(chest) = models.models.iter().position(|m| m.name == CHEST_PART) else {
                    if !o.no_chest.contains(&library) {
                        eprintln!("[cybil's back] {library}: no part {CHEST_PART}: her back stays the game's");
                        o.no_chest.push(library);
                    }
                    continue;
                };
                let forearm = models.models.iter().position(|m| m.name == FOREARM_PART);
                o.hers.push(Her { library: library.clone(), chest, forearm, ..Her::default() });
                o.hers.len() - 1
            }
        };
        let her = &mut o.hers[at];
        // Made once a look: with every look she is drawn in made, nothing is built (a cost on the game's thread).
        if looks_of(kind).iter().all(|look| her.made.iter().any(|(l, _)| l == look)) {
            continue;
        }
        let chest = her.chest_mesh.get(s, &format!("meshes/{library}.{}", her.chest));
        let forearm = her.forearm.and_then(|f| her.forearm_mesh.get(s, &format!("meshes/{library}.{f}")));
        let picture_name = chest.as_ref().and_then(|c| c.materials.first()).map(|m| m.picture.clone());
        let picture = picture_name.and_then(|n| her.picture.get(s, &n));
        let (Some(chest), Some(picture), Some(standing), Some(anim_file)) = (chest, picture, &standing, &o.anim_file) else {
            continue;
        };
        if creature.iter().any(Option::is_none) || creature.is_empty() || her.forearm.is_some() && forearm.is_none() {
            continue;
        }
        let creature: Vec<&Mesh> = creature.iter().flatten().map(|m| m.as_ref()).collect();
        let writhing: Vec<Vec<V3>> = (CREATURE_FIRST..=CREATURE_LAST).map(|k| creature_triangles(&creature, anim_file, k, &design)).collect();
        let head = torn::creature_frame(&design).rotate([0.0, 0.0, 1.0]);
        let (local, facing) = on_chest(&chest, standing);
        let back = Back::new(&chest, &local, &facing, &picture);
        let wound = back.wound(&writhing, head).unwrap_or_else(|| Wound::fallback(&design));
        let skin = torn::skin_colour(forearm.as_deref(), &picture);
        for &look in looks_of(kind) {
            if her.made.iter().any(|(l, _)| *l == look) {
                continue;
            }
            let tag = match look {
                Look::Possessed => "possessed",
                Look::Saved => "saved",
            };
            let again = if round == 0 { String::new() } else { format!("r{round}-") };
            let picture_name = format!("pictures3d/made-cybil-back-{tag}-{again}{library}");
            let mesh_name = format!("meshes/made-cybil-back-{tag}-{again}{library}.{}", her.chest);
            // The picture before the mesh that names it, so the mesh brings it in.
            let rim = if look == Look::Possessed { back.rim(&wound) } else { Vec::new() };
            s.loads.hand_made(&picture_name, back.picture(&wound, skin, &design, look));
            s.loads.hand_made(&mesh_name, back.mesh(&chest, &picture_name, &rim));
            her.made.push((look, MeshName::new(&mesh_name)));
        }
    }
    // The creature's own meshes: its normals lengthened by its size, so its bones' scale leaves its light as the game's.
    if !o.creature_made && !o.creature_meshes.is_empty() && creature.iter().all(Option::is_some) {
        o.creature_made = true;
        let k = design.size / 100.0;
        for (i, m) in creature.iter().flatten().enumerate() {
            let mut m = (**m).clone();
            m.normals.iter_mut().for_each(|n| *n /= k);
            s.loads.hand_made(&format!("meshes/{made_library}.{i}"), m);
        }
    }
}

/// Each corner of her chest part `chest` on her chest bone (metres) and its normal there, her joints' corners placed
/// and turned by her standing pose (Monster Cybil's keyframe 24, as SH Studio places them).
fn on_chest(chest: &Mesh, standing: &Anim) -> (Vec<V3>, Vec<V3>) {
    let mut bones = Bones::default();
    anim::init_bones(standing, &mut bones);
    anim::set_pose(&Pose::of(standing), &mut bones, STANDING, STANDING, 0);
    let mut world = Vec::new();
    for b in 0..bones.list.len() {
        world.push(Frame::of(&bones.world(b)));
    }
    let chest_bone = world.get(CHEST).copied().unwrap_or(Frame::ID);
    let turn = Frame { t: [0.0; 3], ..chest_bone };
    (0..chest.positions.len() / 3)
        .map(|k| {
            let p = [chest.positions[3 * k], chest.positions[3 * k + 1], chest.positions[3 * k + 2]];
            let n = chest.normals.get(3 * k..3 * k + 3).map_or([0.0; 3], |n| [n[0], n[1], n[2]]);
            let bone = chest.bones.get(k).copied().unwrap_or(CHEST as u16) as usize;
            if bone == CHEST {
                (p, n)
            } else {
                let at = world.get(bone).copied().unwrap_or(Frame::ID);
                (chest_bone.back(at.apply(p)), turn.back(at.rotate(n)))
            }
        })
        .unzip()
}

/// The creature's triangles at keyframe `keyframe` of its animation, its root at the design's place on her chest bone
/// (three corners a triangle, metres on her chest bone).
fn creature_triangles(meshes: &[&Mesh], anim_file: &Anim, keyframe: i32, design: &Design) -> Vec<V3> {
    let mut bones = Bones::default();
    anim::init_bones(anim_file, &mut bones);
    anim::set_pose(&Pose::of(anim_file), &mut bones, keyframe, keyframe, 0);
    let mut world: Vec<Frame> = Vec::with_capacity(bones.list.len());
    for b in &bones.list {
        let f = match b.parent {
            None => torn::creature_frame(design),
            Some(p) => world.get(p).copied().unwrap_or(Frame::ID).then(&Frame::of(&b.local)),
        };
        world.push(f);
    }
    let mut out = Vec::new();
    for m in meshes {
        for t in m.indices.chunks(3) {
            for &k in t {
                let k = k as usize;
                let p = [m.positions[3 * k], m.positions[3 * k + 1], m.positions[3 * k + 2]];
                out.push(world.get(m.bones[k] as usize).copied().unwrap_or(Frame::ID).apply(p));
            }
        }
    }
    out
}

/// Right after the character in place `who` is drawn: Monster Cybil drawn with her torn back, and while the parasite
/// has not come out of her, the creature in it: its animation played for the step, its root on her chest bone at the
/// design's place, drawn with her fade and blend; once it has, her back as saved. Cybil, once saved, drawn with her
/// back as saved.
pub(super) fn draw(w: &mut World, who: usize) {
    let kind = w.chars.list[who].kind;
    let saved = crate::events::story_flag(w, SAVED_HER);
    let look = match kind {
        MONSTER_CYBIL => {
            let out = w.chars.list.iter().any(|c| c.used && c.kind == PARASITE);
            let saving = crate::events::story_flag(w, SAVING_HER);
            let o = &mut w.chars.on_back;
            o.left = (o.left || out) && saving;
            if o.left { Look::Saved } else { Look::Possessed }
        }
        CYBIL | ENDING_CYBIL if saved => Look::Saved,
        _ => return,
    };
    torn_back(w, who, look);
    if look == Look::Possessed {
        draw_creature(w, who);
    }
}

/// Her chest part, where it is drawn this step, drawn with her back made for `look`.
fn torn_back(w: &mut World, who: usize, look: Look) {
    let (id, kind) = (w.chars.list[who].id, w.chars.list[who].kind);
    let her = Id::of(meshes::CHARACTER, id as u32 as u64);
    let World { chars, clock, .. } = w;
    let Some(library) = chars.models.kind(kind).map(|m| m.name.clone()) else { return };
    let Some(made) = chars.on_back.hers.iter().find(|h| h.library == library) else { return };
    let Some((_, mesh)) = made.made.iter().find(|(l, _)| *l == look) else { return };
    if chars.drawn.tick != Some(clock.ticks) {
        return;
    }
    if let Some(d) = chars.drawn.list.iter_mut().find(|d| d.id == her)
        && d.parts.iter().any(|&(p, _)| p == made.chest)
    {
        d.own_meshes = vec![(made.chest, mesh.clone())];
    }
}

/// The creature on her back for the step: its animation played, its root on her chest bone at the design's place,
/// drawn with her fade and blend.
fn draw_creature(w: &mut World, who: usize) {
    let table = npc::table_named(w, TABLE);
    let World { chars, data, clock, .. } = w;
    let o = &mut chars.on_back;
    let (Some(_), Some(file), Some(design), true) = (&o.library, o.anim_file.clone(), o.design, o.creature_made) else { return };
    let Some(info) = table
        .and_then(|t| chars.map_anims.get(t))
        .and_then(|t| t.get(super::anim_status(ANIMATION, true) as usize).copied())
    else {
        return;
    };
    let Some(chest) = chars.models.kind_mut(MONSTER_CYBIL).map(|m| {
        m.bones.fit(CHEST + 1);
        m.bones.world(CHEST)
    }) else {
        return;
    };
    // Set up once: playing its animation from its first keyframe, unlocked and shown.
    if o.anim.status == 0 {
        o.anim = ModelAnim { status: super::anim_status(ANIMATION, true) as u8, unlocked: true, visible: true, ..ModelAnim::default() };
        o.anim.time = info.start_keyframe.max(0) as i32 * 4096;
        o.anim.keyframe = info.start_keyframe.max(0);
    }
    o.bones.fit(1);
    o.bones.list[0].local = maths::compose(&chest, &torn::creature_frame(&design).game());
    for bone in &mut o.bones.list {
        bone.fresh = 0;
    }
    anim::play(&mut o.anim, &info, &Pose::of(&file), &mut o.bones, clock.delta_time, &mut || 0);
    let c = &chars.list[who];
    let id = Id::of(meshes::ON_BACK, c.id as u32 as u64);
    let Some(mut drawn) = models::draw_model(data, true, &o.creature_library(), &o.skeleton, &mut o.bones, PARASITE, c.fade, 0, id) else { return };
    let her = Id::of(meshes::CHARACTER, c.id as u32 as u64);
    // Her blend, and her jump when a rule placed her this step: it rides her back there.
    (drawn.blend, drawn.cut) = chars.drawn.in_tick(clock.ticks).iter().find(|d| d.id == her).map_or((drawn.blend, false), |d| (d.blend, d.cut));
    chars.drawn.add(clock.ticks, drawn);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anim::Bone;
    use crate::chars::testing::{anim as test_anim, cheryl_table, data, world};
    use crate::chars::{Character, KindModel, load_map_anims};
    use crate::maths::Transform;
    use crate::records::maps::Map;
    use crate::records::models::Model;

    const ONE: [[i32; 3]; 3] = [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]];
    const CHEST_AT: Transform = Transform { rotation: ONE, translation: [100, -200, 300] };

    /// The park with the parasite's table, Monster Cybil (id 7) in place 0 with her chest bone at `CHEST_AT`, drawn
    /// with her chest (part 4), and the parasite's model and animation in, its meshes made.
    fn park() -> World {
        let mut d = data();
        d.maps.maps.push(Map { name: "map6_s04".into(), anim_tables: vec![cheryl_table()], anim_characters: vec![TABLE.into()], ..Map::default() });
        let mut w = world(d);
        w.map.name = "map6_s04".into();
        load_map_anims(&mut w);
        let mut her = KindModel::default();
        her.kind = MONSTER_CYBIL;
        her.name = "CHARA-MSB".into();
        her.bones.fit(2);
        her.bones.list[0].local = Transform { rotation: ONE, translation: [0; 3] };
        her.bones.list[1] = Bone { parent: Some(0), local: CHEST_AT, ..Bone::default() };
        w.chars.models.kinds.push(her);
        w.chars.list = vec![Character { id: 7, kind: MONSTER_CYBIL, used: true, ..Character::default() }];
        let library = Models {
            models: vec![Model { name: "01BODY_T".into(), ..Model::default() }],
            draw_order: crate::records::chunks::Numbers(vec![0]),
            ..Models::default()
        };
        let o = &mut w.chars.on_back;
        let parts = LibraryParts(&library);
        o.skeleton.init(1);
        o.skeleton.assign_parts(&parts);
        o.skeleton.number_bones_by_name(&parts);
        o.skeleton.show_all(true);
        o.library = Some(Arc::new(library));
        let file = test_anim();
        anim::init_bones(&file, &mut o.bones);
        o.anim_file = Some(Arc::new(file));
        o.design = Some(torn::SAVED);
        o.creature_made = true;
        let looks = [(Look::Possessed, "meshes/torn-possessed"), (Look::Saved, "meshes/torn-saved")];
        o.hers = vec![Her { library: "CHARA-MSB".into(), chest: 4, made: looks.map(|(l, n)| (l, MeshName::new(n))).to_vec(), ..Her::default() }];
        w
    }

    /// A new step with her drawn (her chest among her parts): the creature's root as drawn, if it is, and the mesh her
    /// chest is drawn with.
    fn step(w: &mut World) -> (Option<Transform>, Option<String>) {
        w.clock.ticks += 1;
        let her = models::DrawnCharacter { id: Id::of(meshes::CHARACTER, 7), parts: vec![(4, 1)], ..Default::default() };
        w.chars.drawn.add(w.clock.ticks, her);
        draw(w, 0);
        let library = w.chars.on_back.creature_library();
        let drawn = w.chars.drawn.in_tick(w.clock.ticks);
        let root = drawn.iter().find(|d| d.id == Id::of(meshes::ON_BACK, 7)).map(|d| {
            assert_eq!(d.parts, vec![(0, 1)], "its body on its bone 1");
            assert_eq!(d.library, library);
            d.bones[0]
        });
        let chest = drawn.iter().find(|d| d.id == Id::of(meshes::CHARACTER, 7)).and_then(|d| d.own_meshes.first()).map(|(_, m)| m.as_str().to_string());
        (root, chest)
    }

    /// Possessed: the creature drawn after her at the design's place on her chest bone, her chest torn with the wound;
    /// once the game's parasite is out after flag 462, the creature gone and her back as saved, still so once that one
    /// is let go; with the flag clear (a game from before) possessed again.
    #[test]
    fn rides_her_back_until_it_comes_out() {
        let mut w = park();
        let want = maths::compose(&CHEST_AT, &torn::creature_frame(&torn::SAVED).game());
        assert_eq!(step(&mut w), (Some(want), Some("meshes/torn-possessed".into())));
        w.chars.list.push(Character { id: 8, kind: PARASITE, used: true, ..Character::default() });
        assert!(step(&mut w).0.is_some(), "the flag clear: not coming out");
        w.save.set_story_flag(SAVING_HER);
        assert_eq!(step(&mut w), (None, Some("meshes/torn-saved".into())), "come out");
        w.chars.list.pop();
        assert_eq!(step(&mut w), (None, Some("meshes/torn-saved".into())), "gone for good");
        w.save.clear_story_flag(SAVING_HER);
        assert!(step(&mut w).0.is_some(), "a game from before");
    }

    /// A step a rule placed her in (handed over as a jump): the creature on her back jumps with her, and walks with her
    /// again the step after.
    #[test]
    fn jumps_with_her() {
        let mut w = park();
        let creature = |w: &World| w.chars.drawn.in_tick(w.clock.ticks).iter().find(|d| d.id == Id::of(meshes::ON_BACK, 7)).map(|d| d.cut);
        w.clock.ticks += 1;
        let her = models::DrawnCharacter { id: Id::of(meshes::CHARACTER, 7), parts: vec![(4, 1)], cut: true, ..Default::default() };
        w.chars.drawn.add(w.clock.ticks, her);
        draw(&mut w, 0);
        assert_eq!(creature(&w), Some(true));
        step(&mut w);
        assert_eq!(creature(&w), Some(false));
    }

    /// A new save of the design while the game runs: read again and made again under new names (the first made ones
    /// are kept on the card under theirs); until made, the creature not drawn and her chest as the game's.
    #[test]
    fn a_new_design_is_made_again() {
        let mut w = park();
        assert_eq!(w.chars.on_back.creature_library(), CREATURE_LIBRARY);
        w.chars.on_back.saved_again();
        let o = &w.chars.on_back;
        assert!(o.design.is_none() && !o.creature_made && o.hers[0].made.is_empty());
        assert_eq!(step(&mut w), (None, None), "not made yet");
        let o = &mut w.chars.on_back;
        o.design = Some(torn::SAVED);
        o.creature_made = true;
        o.hers[0].made = vec![(Look::Possessed, MeshName::new("meshes/torn-possessed-again"))];
        assert_eq!(o.creature_library(), format!("{CREATURE_LIBRARY}-r1"));
        assert_eq!(step(&mut w).1, Some("meshes/torn-possessed-again".into()));
    }

    /// Her back is built once a look: with every record in and both her looks made, a step builds nothing (the
    /// build is a cost on the game's thread); a look to make again (a new save of the design) builds it once more.
    #[test]
    fn her_back_is_built_once() {
        let mut d = data();
        d.tables3d.characters = vec![Default::default(); PARASITE as usize + 1];
        d.tables3d.characters[MONSTER_CYBIL as usize].animation_file = 0;
        d.files = vec![crate::data::FileInfo { folder: "CHARA".into(), name: "MSB.ANM".into(), ..Default::default() }];
        let mut w = park();
        w.data = Arc::new(d);
        w.chars.models.kinds[0].library = Some(Arc::new(Models::default()));
        let chest = Mesh { materials: vec![engine::assets::Material { picture: "pictures3d/her".into(), ..Default::default() }], ..Mesh::default() };
        let picture = Picture { width: 4, height: 4, layers: 3, texels: vec![255; 4 * 4 * 4 * 3] };
        let o = &mut w.chars.on_back;
        o.asked = true;
        o.standing = Read::In(Arc::new(test_anim()));
        o.creature_meshes = vec![Read::In(Arc::new(Mesh::default()))];
        o.hers[0].chest_mesh = Read::In(Arc::new(chest));
        o.hers[0].picture = Read::In(Arc::new(picture));
        let builds = |w: &mut World| {
            torn::BUILDS.with(|b| b.set(0));
            crate::chars::testing::with_services(std::path::Path::new("/nonexistent"), |s| load(w, s));
            torn::BUILDS.with(|b| b.get())
        };
        assert_eq!(builds(&mut w), 0, "both looks made: nothing built");
        w.chars.on_back.hers[0].made.clear();
        assert_eq!(builds(&mut w), 1, "made again, once for both looks");
        assert_eq!(w.chars.on_back.hers[0].made.len(), 2);
        assert_eq!(builds(&mut w), 0, "and not again");
    }

    /// A record that is not there: missing, said once (the loads say nothing of a missing record), never asked again;
    /// her back stays the game's.
    #[test]
    fn a_record_not_read_is_missing() {
        let mut r: Read<Mesh> = Read::Not;
        crate::chars::testing::with_services(std::path::Path::new("/nonexistent"), |s| {
            assert!(r.get(s, "meshes/none.0").is_none());
            s.loads.settle();
            for _ in 0..3 {
                assert!(r.get(s, "meshes/none.0").is_none());
            }
        });
        assert!(matches!(r, Read::Missing));
    }

    /// Cybil (SIBYL) drawn plain until she is saved (flag 449), then with her back as saved; never the creature.
    #[test]
    fn saved_cybil_keeps_her_torn_back() {
        let mut w = park();
        w.chars.models.kinds[0].kind = CYBIL;
        w.chars.models.kinds[0].name = "CHARA-SIBYL".into();
        w.chars.list[0].kind = CYBIL;
        w.chars.on_back.hers[0].library = "CHARA-SIBYL".into();
        assert_eq!(step(&mut w), (None, None), "not saved");
        w.save.set_story_flag(SAVED_HER);
        assert_eq!(step(&mut w), (None, Some("meshes/torn-saved".into())));
        w.chars.list[0].kind = ENDING_CYBIL;
        w.chars.models.kinds[0].kind = ENDING_CYBIL;
        assert_eq!(step(&mut w), (None, Some("meshes/torn-saved".into())), "in the endings");
    }
}
