// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! A feature, not the game's rule (the owner's word, Nov 15, 2026): Harry's flashlight and pocket radio drawn on him as
//! the owner designed and placed them in SH Studio (its On Harry page: ~/projects/sh-studio, port/studio/src/
//! on_harry_page.rs, on_harry_model.rs, on_harry_kit.rs; the same rules here, design.rs and kit.rs). In the game Harry
//! has no flashlight or radio on him; the flashlight is only the light's glow at a point on his chest.
//!
//! What he chose reaches the game as SH Studio's Save writes it: a settings line an item, `on_harry.<item>` (its
//! on-harry.txt line: `design | placement | size% | in the pocket | colour .. | case ..`), and the designs' folders
//! copied into the app's folder (`on-harry/<design>/`: item.txt, mesh.obj, picture.png, placements.txt), which the app
//! reads at its start (`OnHarry::files`). No line, no design: nothing is drawn.
//!
//! When: an item shows while Harry has it in his inventory and it is switched On there (the game's own On/Off: the
//! flashlight's is the save's item toggle 2 clear, the radio's toggle 1 set); Off, or before he has it, he is drawn as
//! the game draws him, his pockets as they were. The flashlight's light stays where the game puts it, and the lamp is
//! worn exactly where his saved placement puts it (the owner, Nov 15, 7:55 pm: nothing snapped to the light; he places
//! the glass behind the glow himself in SH Studio). The item view's flashlight (the inventory, the close-up as it is
//! picked up) is drawn in the same pocket (`make_item_view`).
//!
//! How: once Harry's model is in, each item's mesh is made from its design on its bone (the placement's place, turn
//! and size; at a breast pocket, the pocket of his jacket round it from his own picture), handed to the drawing as a
//! record made in memory (engine::loads `hand_made`) and drawn as a part of Harry on that bone, so it moves with his
//! bones in every animation and the game's light lights it as it lights him. The radio in his back pocket: pressed
//! into his seat, and his own parts on that bone made again with his seat on that side as cloth over it (kit.rs
//! `seat_cloth`), drawn in place of his own while the radio is On. Nothing of the game's rules changes.

mod design;
mod kit;

use std::sync::Arc;

use engine::Services;
use engine::assets::{Material, Mesh, MeshPart, Picture};
use engine::scene::MeshName;

use super::HARRY;
use super::on_back::Read;
use crate::World;
use crate::anim::{self, Bones, Pose};
use crate::environment::FLASHLIGHT_OFF;
use crate::items::{FLASHLIGHT, POCKET_RADIO};
pub use design::{DesignFiles, Rgba};
use design::{Corner, Design, Frame, Holder, Pick, Placement, V3};

/// The save's item toggle that the radio is on.
const RADIO_ON: u32 = 1;

/// The settings' lines: `on_harry.<item>`.
const KEYS: &str = "on_harry.";

/// An item worn: the game's item it is, the design and placement picked, and the pick.
#[derive(Clone, Debug)]
struct Worn {
    item: u8,
    design: Design,
    at: usize,
    pick: Pick,
    /// The time the designs were read (0 at the start; each new save SH Studio makes while the game runs one more), in
    /// its made records' names so a new save's records are new ones.
    round: u32,
    /// Made: its mesh on its bone, and his parts made again for it (his seat over the radio).
    made: Option<(MeshName, u16, Vec<(usize, MeshName)>)>,
}

impl Worn {
    fn placement(&self) -> &Placement {
        &self.design.placements[self.at]
    }

    /// In a pocket: its neck and what holds it, the design in it.
    fn in_pocket(&self) -> Option<(f32, Holder)> {
        let p = self.placement();
        p.pocket.filter(|_| !self.pick.outside).map(|neck| (neck, p.holder))
    }
}

/// Harry's things: the designs' folders as the app read them, the items picked (read once from the settings), and
/// his records the made meshes come from.
#[derive(Clone, Debug, Default)]
pub struct OnHarry {
    /// The designs' folders in the app's folder (`on-harry/<design>/`), read by the app at its start.
    pub files: Vec<DesignFiles>,
    worn: Option<Vec<Worn>>,
    /// His parts' meshes the made ones come from (by part), and his picture.
    meshes: Vec<(usize, Read<Mesh>)>,
    picture: Read<Picture>,
    /// His picture once in (its name), for the item view's pocket.
    harry_picture: Option<(String, Arc<Picture>)>,
    /// The flashlight's model as the item view shows it, and the same in its pocket (made once; none: not made, or
    /// nothing to make).
    item_mesh: Read<Mesh>,
    item_view: Option<Option<MeshName>>,
    /// The flashlight in its pocket as made for the item view, and the game's model's bounds (least, most).
    cased: Option<(Arc<Mesh>, [V3; 2])>,
    /// The flashlight lying where a place shows it (the café's counter): each model's mesh asked for, and the same in
    /// its pocket once made (none inside: nothing to make).
    lying: Vec<(MeshName, Read<Mesh>, Option<Option<MeshName>>)>,
    /// The time the designs were read: 0 at the start, one more at each new save (`saved_again`).
    round: u32,
    /// The flashlight was switched Off in the item screen (not by the light button in play): then its device is not
    /// drawn. Only the device's showing reads it; the game's rules do not (the one toggle bit is theirs). Cleared when
    /// the light is on, and when a save is loaded or a game starts.
    pub switched_off_in_item_screen: bool,
}

impl OnHarry {
    /// SH Studio saved the picks or the designs again while the game runs: `files` are the designs' folders as now,
    /// the picks read again from the settings and made again at the next draw (Version 1's rule for SH Studio's files:
    /// a new save taken while the game runs).
    pub fn saved_again(&mut self, files: Vec<DesignFiles>) {
        self.files = files;
        self.round += 1;
        self.worn = None;
        self.item_view = None;
        self.cased = None;
        self.lying.iter_mut().for_each(|l| l.2 = None);
    }
}

/// A made record's name's end for `round`: none at the start, `-r<round>` after a new save.
fn round_end(round: u32) -> String {
    if round == 0 { String::new() } else { format!("-r{round}") }
}

/// The items picked in the settings whose design and placement are among the designs' folders (a line naming another
/// is said and left out).
fn picked(settings: &engine::settings::Settings, files: &[DesignFiles], round: u32) -> Vec<Worn> {
    let mut out = Vec::new();
    for (key, line) in settings.under(KEYS) {
        let name = &key[KEYS.len()..];
        let item = match name.to_ascii_lowercase().as_str() {
            "flashlight" => FLASHLIGHT,
            "radio" => POCKET_RADIO,
            _ => {
                eprintln!("[on harry] {key}: no such item (flashlight, radio)");
                continue;
            }
        };
        let Some(pick) = Pick::parse(line) else {
            eprintln!("[on harry] {key}={line}: not a pick");
            continue;
        };
        let Some(f) = files.iter().find(|f| f.id == pick.design) else {
            eprintln!("[on harry] {key}: no design {} in the app's on-harry folder", pick.design);
            continue;
        };
        let design = match Design::read(f) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("[on harry] {key}: {e}");
                continue;
            }
        };
        if !design.item.eq_ignore_ascii_case(name) {
            eprintln!("[on harry] {key}: {} is a design of the {}", design.id, design.item);
            continue;
        }
        let Some(at) = design.placements.iter().position(|p| p.name == pick.placement) else {
            eprintln!("[on harry] {key}: {} has no placement {}", design.id, pick.placement);
            continue;
        };
        out.push(Worn { item, design, at, pick, round, made: None });
    }
    out
}

/// What Harry wears this step: meshes added on his bones, and his parts drawn with meshes made for them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wearing {
    pub added: Vec<(MeshName, u16)>,
    pub own: Vec<(usize, MeshName)>,
}

/// Each time Harry is drawn: the items picked read (once), made once his model is in, and what he wears this step:
/// each made item he has and has switched On.
pub(super) fn wearing(w: &mut World, s: &mut Services<'_>) -> Wearing {
    let o = &mut w.chars.on_harry;
    if o.worn.is_none() {
        o.worn = Some(picked(s.settings, &o.files, o.round));
    }
    if o.worn.as_ref().is_some_and(Vec::is_empty) {
        return Wearing::default();
    }
    make(w, s);
    make_item_view(w, s);
    make_lying(w, s);
    let mut out = Wearing::default();
    let toggles = w.save.item_toggles;
    if toggles & FLASHLIGHT_OFF == 0 {
        w.chars.on_harry.switched_off_in_item_screen = false;
    }
    let hidden = w.chars.on_harry.switched_off_in_item_screen;
    for worn in w.chars.on_harry.worn.iter().flatten() {
        let on = match worn.item {
            FLASHLIGHT => !hidden,
            _ => toggles & RADIO_ON != 0,
        };
        let Some((mesh, bone, own)) = &worn.made else { continue };
        if on && w.save.items.iter().any(|slot| slot.item == worn.item) {
            out.added.push((mesh.clone(), *bone));
            out.own.extend(own.iter().cloned());
        }
    }
    out
}

/// His bones' systems at rest (his base animation's keyframe 0, his root at the world's origin), as SH Studio poses
/// him to fit his seat to the radio.
fn rest(file: &crate::records::anims::Anim) -> Vec<Frame> {
    let mut bones = Bones::default();
    anim::init_bones(file, &mut bones);
    anim::set_pose(&Pose::of(file), &mut bones, 0, 0, 0);
    (0..bones.list.len()).map(|b| Frame::of(&bones.world(b))).collect()
}

/// Once Harry's model and animation are in: each item's records asked (his parts on its bone, his picture), and once
/// in, its meshes made and handed to the drawing.
fn make(w: &mut World, s: &mut Services<'_>) {
    let Some(harry) = w.chars.models.kind(HARRY) else { return };
    let (Some(_), Some(file), true) = (&harry.library, harry.anim_file.clone(), harry.made) else { return };
    let library = harry.name.clone();
    let nodes: Vec<(usize, usize)> = harry.skeleton.nodes.iter().map(|n| (n.part as usize, n.bone as u8 as usize)).collect();
    let o = &mut w.chars.on_harry;
    let Some(worn) = o.worn.as_mut() else { return };
    if worn.iter().all(|x| x.made.is_some()) {
        return;
    }
    // His parts on the items' bones, and his picture (named by them).
    for x in worn.iter() {
        for &(part, bone) in &nodes {
            if bone == x.placement().bone && !o.meshes.iter().any(|(p, _)| *p == part) {
                o.meshes.push((part, Read::default()));
            }
        }
    }
    let mut meshes: Vec<(usize, Option<Arc<Mesh>>)> = Vec::new();
    for (part, r) in &mut o.meshes {
        meshes.push((*part, r.get(s, &format!("meshes/{library}.{part}"))));
    }
    if meshes.iter().any(|(_, m)| m.is_none()) {
        return;
    }
    let Some(picture_name) = meshes.iter().flat_map(|(_, m)| m.iter()).find_map(|m| m.materials.first()).map(|m| m.picture.clone()) else { return };
    let Some(picture) = o.picture.get(s, &picture_name) else { return };
    o.harry_picture = Some((picture_name.clone(), picture.clone()));
    let rest = rest(&file);
    for x in worn.iter_mut().filter(|x| x.made.is_none()) {
        let mine: Vec<(usize, &Mesh)> = meshes
            .iter()
            .filter(|(part, _)| nodes.iter().any(|&(p, b)| p == *part && b == x.placement().bone))
            .filter_map(|(part, m)| m.as_deref().map(|m| (*part, m)))
            .collect();
        x.made = Some(made(s, x, &picture_name, &picture, &mine, &rest));
    }
}

/// A made mesh's name's part for a pick: its design, placement, size, in or out, colours.
fn tag(x: &Worn) -> String {
    let c = |c: Option<design::Rgb>| c.map_or_else(|| "own".to_string(), design::hex);
    format!("{}-{}-{}-{}-{}-{}{}", x.design.id, x.at, x.pick.size, if x.pick.outside { "out" } else { "in" }, c(x.pick.colour), c(x.pick.case), round_end(x.round))
}

/// His picture's colour rows one under the other, as SH Studio holds it (the pocket's texels are named so).
fn rows_of(p: &Picture) -> Rgba {
    Rgba { w: p.width, h: p.height * p.layers, px: p.texels.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect() }
}

/// A picture of one row made from an RGBA one: a hole clear, every other texel solid.
fn picture_of(p: &Rgba) -> Picture {
    Picture { width: p.w, height: p.h, layers: 1, texels: p.px.iter().flat_map(|c| [c[0], c[1], c[2], if c[3] == 0 { 0 } else { 255 }]).collect() }
}

/// A material drawing picture `name`'s row `layer`, solid and dithered, as his own parts' are (the game draws every part
/// of its models with its draw mode's dither on: undithered, its light would be cut to the console's 5 bits).
fn material(name: &str, layer: u32) -> Material {
    Material { picture: name.to_string(), layer, dither: true, ..Material::default() }
}

/// The corners and triangles of a mesh being made: corners added in threes, a part a material.
#[derive(Default)]
struct Making {
    mesh: Mesh,
}

impl Making {
    /// A triangle: its corners' places (metres on their bones), normals, texel places, shades and bones, in material
    /// `material` (a new part when it is not the last part's).
    fn triangle(&mut self, material: u32, corners: [(V3, V3, [f32; 2], [u8; 4], u16); 3]) {
        let m = &mut self.mesh;
        let first = m.indices.len() as u32;
        match m.parts.last_mut() {
            Some(p) if p.material == material => p.count += 3,
            _ => m.parts.push(MeshPart { material, first, count: 3, ..MeshPart::default() }),
        }
        for (p, n, uv, colour, bone) in corners {
            m.indices.push((m.positions.len() / 3) as u32);
            m.positions.extend(p);
            m.normals.extend(n);
            m.places.extend(uv);
            m.colours.extend(colour);
            m.bones.push(bone);
        }
    }

    /// A triangle seen from both sides (the game leaves out a face turned away from the camera; SH Studio draws its
    /// designs and pockets from both sides): the triangle, and the same turned the other way.
    fn both_sides(&mut self, material: u32, c: [(V3, V3, [f32; 2], [u8; 4], u16); 3]) {
        self.triangle(material, c);
        self.triangle(material, [c[0], c[2], c[1]]);
    }

    fn done(mut self) -> Mesh {
        let m = &mut self.mesh;
        let mut b = [f32::MAX, f32::MAX, f32::MAX, f32::MIN, f32::MIN, f32::MIN];
        for p in m.positions.chunks_exact(3) {
            for k in 0..3 {
                b[k] = b[k].min(p[k]);
                b[k + 3] = b[k + 3].max(p[k]);
            }
        }
        m.bounds = if m.positions.is_empty() { [0.0; 6] } else { b };
        self.mesh
    }
}

/// How far the cloth is laid over his own seat (metres; ours: clear of it in depth, too little to be seen).
const OVER: f32 = 0.0015;

/// As his own corners are shaded: the picture as it is.
const PLAIN: [u8; 4] = [128, 128, 128, 128];

/// Item `x` made: its mesh (the design and, at a breast pocket, the pocket round it) on its bone, handed to the
/// drawing, and his parts on that bone made again with his seat as cloth over a radio in his back pocket.
fn made(s: &mut Services<'_>, x: &Worn, picture_name: &str, picture: &Picture, mine: &[(usize, &Mesh)], rest: &[Frame]) -> (MeshName, u16, Vec<(usize, MeshName)>) {
    let p = x.placement();
    let bone = p.bone as u16;
    let f = p.frame(x.pick.scale());
    let tag = tag(x);
    // The design's picture in its colour.
    let colour = x.pick.colour.map_or_else(|| "own".to_string(), design::hex);
    let design_picture = format!("pictures3d/made-on-harry-{}-{colour}{}", x.design.id, round_end(x.round));
    let pic = x.pick.colour.map_or_else(|| x.design.picture.clone(), |c| kit::recolour(&x.design.picture, c));
    s.loads.hand_made(&design_picture, picture_of(&pic));
    let mut materials = vec![material(&design_picture, 0)];
    // In his back pocket the radio pressed into his seat.
    let corners = match x.in_pocket() {
        Some((neck, Holder::Trousers)) => kit::pressed_in(&x.design.corners, neck),
        _ => x.design.corners.clone(),
    };
    let mut making = Making::default();
    let (w, h) = (x.design.picture.w as f32, x.design.picture.h as f32);
    let placed = |c: &Corner| (f.apply(design::from_design(c.p)), design::normalize(f.rotate(design::from_design(c.n))));
    for t in corners.chunks_exact(3) {
        let c = [0, 1, 2].map(|k| {
            let (at, n) = placed(&t[k]);
            (at, n, [t[k].uv[0] * w, t[k].uv[1] * h], PLAIN, bone)
        });
        making.both_sides(0, c);
    }
    // At a breast pocket: the pocket of his jacket round it, from his picture (in its colour if given).
    if let Some((neck, Holder::Case)) = x.in_pocket() {
        let body: Vec<V3> = x.design.corners.iter().map(|c| c.p).collect();
        let case = kit::case_shape(&body, neck);
        let (name, layer, row_h) = case_picture(s, x, picture_name, picture, &case);
        materials.push(material(&name, layer));
        for t in case.chunks_exact(3) {
            let c = [0, 1, 2].map(|k| {
                let (at, n) = placed(&t[k]);
                (at, n, [t[k].uv[0], t[k].uv[1] - layer as f32 * row_h], PLAIN, bone)
            });
            making.both_sides(1, c);
        }
    }
    let mut mesh = making.done();
    mesh.materials = materials;
    let name = format!("meshes/made-on-harry-{tag}");
    s.loads.hand_made(&name, mesh);
    let own = match x.in_pocket() {
        Some((neck, Holder::Trousers)) => seat(s, x, &f, neck, mine, rest, &tag),
        _ => Vec::new(),
    };
    (MeshName::new(&name), bone, own)
}

/// The breast pocket's picture: his own (the pocket in his jacket's leather) or his with the pocket's texels in the
/// pick's colour (made once), the colour row the pocket's texels `case` are in, and a row's height.
fn case_picture(s: &mut Services<'_>, x: &Worn, picture_name: &str, picture: &Picture, case: &[Corner]) -> (String, u32, f32) {
    let row_h = picture.height.max(1) as f32;
    let layer = case.first().map_or(0, |c| (c.uv[1] / row_h).floor() as u32);
    let name = match x.pick.case {
        None => picture_name.to_string(),
        Some(c) => {
            let name = format!("pictures3d/made-on-harry-case-{}", design::hex(c));
            s.loads.hand_made(&name, in_colour(picture, c));
            name
        }
    };
    (name, layer, row_h)
}

/// His picture with the pocket's texels in colour `c`.
fn in_colour(picture: &Picture, c: design::Rgb) -> Picture {
    let coloured = kit::holder_picture(&rows_of(picture), c);
    Picture { width: picture.width, height: picture.height, layers: picture.layers, texels: coloured.px.iter().flatten().copied().collect() }
}

/// The pocket's picture for the flashlight lying in a place, handed to the drawing: the pocket's colour row (`layer`) of
/// the picture it has on him, made a place's (`meshes::row_of_a_place`): his jacket's texels take the fog as a
/// character's do, and as a place's the pocket lay black in the café's haze.
fn lying_picture(s: &mut Services<'_>, x: &Worn, picture: &Picture, layer: u32) -> String {
    let coloured = x.pick.case.map(|c| in_colour(picture, c));
    let name = format!("pictures3d/made-on-harry-lying-case-{}", x.pick.case.map_or_else(|| "own".to_string(), design::hex));
    s.loads.hand_made(&name, crate::map::meshes::row_of_a_place(coloured.as_ref().unwrap_or(picture), layer));
    name
}

/// The flashlight as the item view shows it (the inventory's ring and the close-up as it is picked up), when his
/// flashlight is the game's own in its breast pocket: the game's model, its body below the neck in the same pocket of
/// his jacket as on him (closed behind, as it is seen on its own), its head as the game has it. Made once his picture is in; the item view draws it in place of
/// the game's model (`item_view_mesh`).
fn make_item_view(w: &mut World, s: &mut Services<'_>) {
    if w.chars.on_harry.item_view.is_some() {
        return;
    }
    let name = crate::items::view::model_of_file(w, crate::items::picked_up::model_file(FLASHLIGHT), 0);
    let o = &mut w.chars.on_harry;
    let Some(x) = o.worn.iter().flatten().find(|x| x.item == FLASHLIGHT) else {
        o.item_view = Some(None);
        return;
    };
    let Some((neck, Holder::Case)) = x.in_pocket() else {
        o.item_view = Some(None);
        return;
    };
    let Some((picture_name, picture)) = o.harry_picture.clone() else { return };
    let Some(model) = o.item_mesh.get(s, name.as_str()) else { return };
    let x = x.clone();
    let made = format!("meshes/made-on-harry-item-{}", tag(&x));
    let cased = in_its_pocket(s, &x, neck, &model, &picture_name, &picture);
    o.item_view = Some(cased.as_ref().map(|mesh| {
        s.loads.hand_made(&made, mesh.clone());
        MeshName::new(&made)
    }));
    o.cased = cased.map(|mesh| (Arc::new(mesh), bounds_of(&model)));
}

/// A mesh's corners' least and most.
fn bounds_of(m: &Mesh) -> [V3; 2] {
    m.positions.chunks_exact(3).fold([[f32::MAX; 3], [f32::MIN; 3]], |[lo, hi], p| [[0, 1, 2].map(|a| lo[a].min(p[a])), [0, 1, 2].map(|a| hi[a].max(p[a]))])
}

/// The flashlight lying where a place shows it (asked for by `lying_mesh`): the one flashlight, the game's item model
/// in its pocket as the item view shows it, laid where the place's own lamp lies (the owner, Nov 15, 6:45 pm: "one
/// flashlight model with the case, used everywhere"). The place's lamp (the café's, a simpler model of the same lamp,
/// in the same axes: its lens at its +z end, lying on its back) gives the place and the size: the item model sized to
/// its length, centred on it, its back where the place's lamp's is. Its pocket takes the place's fog, as the things
/// round it do (`lying_picture`).
fn make_lying(w: &mut World, s: &mut Services<'_>) {
    let o = &mut w.chars.on_harry;
    if o.lying.iter().all(|l| l.2.is_some()) {
        return;
    }
    let Some((cased, [ilo, ihi])) = o.cased.clone() else {
        if o.item_view == Some(None) {
            o.lying.iter_mut().for_each(|l| l.2 = Some(None));
        }
        return;
    };
    let Some(x) = o.worn.iter().flatten().find(|x| x.item == FLASHLIGHT) else { return };
    let Some((_, picture)) = &o.harry_picture else { return };
    for (plain, read, made) in o.lying.iter_mut().filter(|l| l.2.is_none()) {
        let Some(model) = read.get(s, plain.as_str()) else { continue };
        let [llo, lhi] = bounds_of(&model);
        let k = (lhi[2] - llo[2]) / (ihi[2] - ilo[2]).max(1e-6);
        // Centred across and along; its back (its most y: the game's y is down) on what the place's lamp lies on.
        let (mut ic, mut lc) = ([0, 1, 2].map(|a| (ilo[a] + ihi[a]) / 2.0), [0, 1, 2].map(|a| (llo[a] + lhi[a]) / 2.0));
        (ic[1], lc[1]) = (ihi[1], lhi[1]);
        let mut mesh = (*cased).clone();
        for p in mesh.positions.chunks_exact_mut(3) {
            for a in 0..3 {
                p[a] = (p[a] - ic[a]) * k + lc[a];
            }
        }
        let [lo, hi] = bounds_of(&mesh);
        mesh.bounds = [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]];
        // (The pocket's material is the last one: `in_its_pocket`.)
        if let Some(pocket) = mesh.materials.last_mut() {
            (pocket.picture, pocket.layer) = (lying_picture(s, x, picture, pocket.layer), 0);
        }
        let name = format!("meshes/made-on-harry-lying-{}{}", plain.as_str().trim_start_matches("meshes/"), round_end(o.round));
        s.loads.hand_made(&name, mesh);
        *made = Some(Some(MeshName::new(&name)));
    }
}

/// The mesh a place draws for its model `name` (its mesh `plain`) in place of the game's: the flashlight lying on the
/// café's counter in the pocket the owner gave it, once made (asked for here the first time); none: the game's own.
pub fn lying_mesh(w: &mut World, name: &str, plain: &MeshName) -> Option<MeshName> {
    if name != crate::maps::places::map0_s01::FLASHLIGHT.0 {
        return None;
    }
    let o = &mut w.chars.on_harry;
    let cased = o.worn.iter().flatten().any(|x| x.item == FLASHLIGHT && matches!(x.in_pocket(), Some((_, Holder::Case))));
    if !cased {
        return None;
    }
    match o.lying.iter().find(|l| &l.0 == plain) {
        Some(l) => l.2.clone().flatten(),
        None => {
            o.lying.push((plain.clone(), Read::default(), None));
            None
        }
    }
}

/// The game's flashlight model `model` with its body in the breast pocket of design `x` (at its neck `neck`), handed to
/// the drawing; none when the design is not the game's model (its shape another's). The design is the model turned
/// into a design's axes (its lens looking forward, its body hanging down: the model's x, z and -y) and sized: found
/// here from the two's bounds, which must agree on all three axes.
fn in_its_pocket(s: &mut Services<'_>, x: &Worn, neck: f32, model: &Mesh, picture_name: &str, picture: &Picture) -> Option<Mesh> {
    let bounds = |pts: &mut dyn Iterator<Item = V3>| pts.fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), p| ([0, 1, 2].map(|a| lo[a].min(p[a])), [0, 1, 2].map(|a| hi[a].max(p[a]))));
    let (dlo, dhi) = bounds(&mut x.design.corners.iter().map(|c| c.p));
    let (ilo, ihi) = bounds(&mut model.positions.chunks_exact(3).map(|p| [p[0], p[1], p[2]]));
    let k = [(dhi[0] - dlo[0]) / (ihi[0] - ilo[0]), (dhi[1] - dlo[1]) / (ihi[2] - ilo[2]), (dhi[2] - dlo[2]) / (ihi[1] - ilo[1])];
    if !k.iter().all(|v| v.is_finite() && (v / k[1] - 1.0).abs() < 0.01) {
        eprintln!("[on harry] {}: not the game's flashlight model: the item view shows the game's own", x.design.id);
        return None;
    }
    let k = k[1];
    let t = [dlo[0] - k * ilo[0], dlo[1] - k * ilo[2], dlo[2] + k * ihi[1]];
    let to_model = |d: V3| [(d[0] - t[0]) / k, -(d[2] - t[2]) / k, (d[1] - t[1]) / k];
    let turn_to_model = |n: V3| [n[0], -n[2], n[1]];
    let body: Vec<V3> = x.design.corners.iter().map(|c| c.p).collect();
    let mut case = kit::case_shape(&body, neck);
    case.extend(kit::case_back(&case));
    let (name, layer, row_h) = case_picture(s, x, picture_name, picture, &case);
    let mut mesh = model.clone();
    let material = mesh.materials.len() as u32;
    mesh.materials.push(material_like(&name, layer, mesh.materials.first()));
    let mut making = Making { mesh };
    for t in case.chunks_exact(3) {
        let c = [0, 1, 2].map(|j| (to_model(t[j].p), turn_to_model(t[j].n), [t[j].uv[0], t[j].uv[1] - layer as f32 * row_h], PLAIN, 0));
        making.both_sides(material, c);
    }
    let mut mesh = making.done();
    if mesh.bones.len() * 3 != mesh.positions.len() {
        mesh.bones.resize(mesh.positions.len() / 3, 0);
    }
    if !mesh.stacks.is_empty() {
        mesh.stacks.resize(mesh.positions.len() / 3, 0);
    }
    Some(mesh)
}

/// A material drawing picture `name`'s row `layer` as the model's own `like` is drawn (its blend and flags), solid; with
/// none, as `material`.
fn material_like(name: &str, layer: u32, like: Option<&Material>) -> Material {
    Material { picture: name.to_string(), layer, see_through: false, ..like.cloned().unwrap_or_else(|| material(name, layer)) }
}

/// The mesh the item view draws for item `item` in place of the game's model: the flashlight in its pocket (none: the
/// game's own).
pub fn item_view_mesh(w: &World, item: u8) -> Option<MeshName> {
    (item == FLASHLIGHT).then(|| w.chars.on_harry.item_view.clone().flatten()).flatten()
}

/// A radio in his back pocket: his parts on its bone (`mine`) made again with his seat on its side as cloth over it,
/// handed to the drawing; the parts made, with their meshes' names.
fn seat(s: &mut Services<'_>, x: &Worn, f: &Frame, neck: f32, mine: &[(usize, &Mesh)], rest: &[Frame], tag: &str) -> Vec<(usize, MeshName)> {
    let p = x.placement();
    let at_rest = |b: u16| rest.get(b as usize).copied().unwrap_or(Frame::ID);
    let bone = at_rest(p.bone as u16);
    let back = |q: V3| {
        let d = design::sub(q, bone.t);
        [0, 1, 2].map(|c| (0..3).map(|r| bone.m[r][c] * d[r]).sum::<f32>())
    };
    // The radio's system in the world at rest, and which side of him it is on.
    let fw = bone.then(f);
    let side = (fw.t[0] - bone.t[0]).signum();
    // A point on the bone into the radio's own centimetres: its system undone (its turn and size).
    let s2 = f.m[0].iter().map(|v| v * v).sum::<f32>().max(1e-12);
    let undo = |q: V3| {
        let d = design::sub(q, f.t);
        design::to_design([0, 1, 2].map(|c| (0..3).map(|r| f.m[r][c] * d[r]).sum::<f32>() / s2))
    };
    let body: Vec<V3> = x.design.corners.iter().map(|c| c.p).filter(|q| q[1] < neck).collect();
    let lo = body.iter().fold([f32::MAX; 2], |a, q| [a[0].min(q[0]), a[1].min(q[1])]);
    let hi = body.iter().fold([f32::MIN; 2], |a, q| [a[0].max(q[0]), a[1].max(q[1])]);
    let all: Vec<V3> = x.design.corners.iter().map(|c| c.p).collect();
    let face = kit::pressed_face(&all, neck);
    let out_dir = f.rotate(design::from_design([0.0, 0.0, 1.0]));
    let axis = |v: V3| design::normalize(f.rotate(design::from_design(v)));
    // His triangles on his back on the radio's side, of every part on its bone: one cloth over them all, so the
    // parts' triangles that share an edge meet point for point.
    let mut theirs: Vec<(usize, usize)> = Vec::new();
    let mut seat_tris: Vec<[(V3, [f32; 2]); 3]> = Vec::new();
    for (i, &(_, m)) in mine.iter().enumerate() {
        let his = His { m, rest, bone: p.bone as u16 };
        for t in 0..m.indices.len() / 3 {
            let ks = his.tri(t);
            let c = [0, 1, 2].map(|a| ks.iter().map(|&k| his.world(k)[a]).sum::<f32>() / 3.0);
            if c[2] < bone.t[2] && (c[0] - bone.t[0]) * side > 0.002 {
                theirs.push((i, t));
                seat_tris.push(ks.map(|k| (undo(back(his.world(k))), his.place(k))));
            }
        }
    }
    if theirs.is_empty() {
        return Vec::new();
    }
    let cloth = kit::seat_cloth(&seat_tris, lo, hi, face, neck);
    let mut made = Vec::new();
    for (i, &(part, m)) in mine.iter().enumerate() {
        if !theirs.iter().any(|&(j, _)| j == i) {
            continue;
        }
        let his = His { m, rest, bone: p.bone as u16 };
        let mut making = Making::default();
        // His triangles as they are, the cloth's own too, under it: the cloth's finer grid meets his unchanged triangles
        // round it (and his thighs') point on line, never corner to corner, and a line of the picture behind would show
        // through the seams; his own seat under the cloth fills them, the cloth laid OVER it, out along his normal. Where
        // the cloth is not lifted it is his seat as it is, so only its lifted pieces are drawn over it.
        for t in 0..m.indices.len() / 3 {
            making.triangle(his.material(t), his.tri(t).map(|k| {
                let (b, q, n) = his.corner(k);
                (q, n, his.place(k), his.shade(k), b)
            }));
        }
        // The cloth: each point on its triangle (on the bone of the corner it is nearest), lifted out along the radio's
        // face; his normal there tipped by the cloth's slope, the pocket's inside its own.
        // A piece of the cloth not lifted at any corner lies on his own seat as it is: his seat under it is that piece.
        let flat = |tri: &[kit::SeatCorner]| tri.iter().all(|c| c.lift == 0.0 && c.n == [0.0; 3]);
        for tri in cloth.chunks_exact(3).filter(|tri| theirs[tri[0].tri].0 == i && !flat(tri)) {
            let t = theirs[tri[0].tri].1;
            let ks = his.tri(t);
            let c = [tri[0], tri[1], tri[2]].map(|sc| {
                let mix = |v: [V3; 3]| [0, 1, 2].map(|a| sc.w[0] * v[0][a] + sc.w[1] * v[1][a] + sc.w[2] * v[2][a]);
                let at = design::add(mix(ks.map(|k| back(his.world(k)))), design::scale(out_dir, sc.lift));
                let his_n = mix(ks.map(|k| {
                    let (b, _, n) = his.corner(k);
                    r_back(&bone, design::add(at_rest(b).rotate(n), bone.t))
                }));
                let length = design::dot(his_n, his_n).sqrt();
                let his_n = design::normalize(his_n);
                let at = design::add(at, design::scale(his_n, OVER));
                let n = if sc.n[2] > 0.0 {
                    axis([sc.n[0], sc.n[1], 0.0])
                } else {
                    design::normalize(design::add(design::add(his_n, design::scale(axis([1.0, 0.0, 0.0]), sc.n[0])), design::scale(axis([0.0, 1.0, 0.0]), sc.n[1])))
                };
                let near = ks[(0..3).max_by(|&a, &b| sc.w[a].total_cmp(&sc.w[b])).unwrap_or(0)];
                let (b, _, _) = his.corner(near);
                let (at, n) = if b == p.bone as u16 {
                    (at, n)
                } else {
                    let r = at_rest(b);
                    (r_back(&r, bone.apply(at)), r_back(&r, design::add(bone.rotate(n), r.t)))
                };
                (at, design::scale(n, length), sc.uv, his.shade(near), b)
            });
            // His seat's cloth keeps his own faces' turn; the pocket's inside is seen from both sides.
            if tri[0].n[2] > 0.0 {
                making.both_sides(his.material(t), c);
            } else {
                making.triangle(his.material(t), c);
            }
        }
        let mut mesh = making.done();
        mesh.materials = m.materials.clone();
        let name = format!("meshes/made-on-harry-seat-{tag}.{part}");
        s.loads.hand_made(&name, mesh);
        made.push((part, MeshName::new(&name)));
    }
    made
}

/// One of his parts' meshes, read corner by corner: its bones at rest, and the bone a corner names none of.
struct His<'a> {
    m: &'a Mesh,
    rest: &'a [Frame],
    bone: u16,
}

impl His<'_> {
    fn tri(&self, t: usize) -> [usize; 3] {
        [0, 1, 2].map(|k| self.m.indices[3 * t + k] as usize)
    }

    /// Corner `k`'s bone, its place and normal on it.
    fn corner(&self, k: usize) -> (u16, V3, V3) {
        let b = self.m.bones.get(k).copied().unwrap_or(self.bone);
        let at = |l: &[f32]| [l[3 * k], l[3 * k + 1], l[3 * k + 2]];
        (b, at(&self.m.positions), at(&self.m.normals))
    }

    /// Corner `k` at rest in the world.
    fn world(&self, k: usize) -> V3 {
        let (b, q, _) = self.corner(k);
        self.rest.get(b as usize).copied().unwrap_or(Frame::ID).apply(q)
    }

    fn place(&self, k: usize) -> [f32; 2] {
        [self.m.places[2 * k], self.m.places[2 * k + 1]]
    }

    fn shade(&self, k: usize) -> [u8; 4] {
        self.m.colours.get(4 * k..4 * k + 4).map_or(PLAIN, |c| [c[0], c[1], c[2], c[3]])
    }

    /// Triangle `t`'s material.
    fn material(&self, t: usize) -> u32 {
        self.m.parts.iter().find(|q| (q.first as usize..(q.first + q.count) as usize).contains(&(3 * t))).map_or(0, |q| q.material)
    }
}

/// A point of the world in system `r` (its rotation a turn: the transpose undoes it).
fn r_back(r: &Frame, q: V3) -> V3 {
    let d = design::sub(q, r.t);
    [0, 1, 2].map(|c| (0..3).map(|k| r.m[k][c] * d[k]).sum::<f32>())
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::draw2d::Texel;

    fn files(id: &str, item: &str) -> DesignFiles {
        DesignFiles {
            id: id.into(),
            item: format!("name = x\nitem = {item}\n"),
            mesh: "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n".into(),
            placements: "[Left breast pocket]\nbone = chest\nat = 7.5 30.8 12\npocket = -1.76\nholder = case\n".into(),
            picture: Rgba { w: 1, h: 1, px: vec![[200, 100, 50, 255]] },
        }
    }

    /// The settings' lines read with the designs' folders: an item's line naming its design and placement is worn;
    /// one naming a design not there, another item's design or no such item is left out.
    #[test]
    fn picks_read_from_the_settings() {
        let dir = std::env::temp_dir().join(format!("on-harry-picks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.txt");
        std::fs::write(
            &path,
            "on_harry.flashlight=flashlight-1-game | Left breast pocket | 85% | in the pocket | colour default | case default\n\
             on_harry.radio=radio-9 | Back pocket, right\non_harry.lamp=flashlight-1-game | Left breast pocket\n",
        )
        .unwrap();
        let settings = engine::settings::Settings::open(&path);
        let worn = picked(&settings, &[files("flashlight-1-game", "Flashlight")], 0);
        assert_eq!(worn.len(), 1);
        assert_eq!((worn[0].item, worn[0].pick.size, worn[0].in_pocket()), (FLASHLIGHT, 85, Some((-1.76, Holder::Case))));
        let worn = picked(&settings, &[files("flashlight-1-game", "Radio")], 0);
        assert!(worn.is_empty(), "a radio's design on the flashlight's line");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// What the drawing is handed, by name.
    #[derive(Clone, Default)]
    struct Handed(std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<String, Vec<u8>>>>);

    impl engine::loads::Drawing for Handed {
        fn ask(&self, _: &str) {}
        fn made(&self, name: &str, bytes: Vec<u8>) {
            self.0.borrow_mut().insert(name.to_string(), bytes);
        }
        fn settle(&self, _: std::time::Duration) -> usize {
            0
        }
    }

    /// The flashlight lying in a place takes the place's fog as the things round it do: its pocket is drawn from a
    /// picture of its own, the pocket's colour row of his texel for texel, each solid texel with the see-through mark,
    /// a clear one still clear. The item view's keeps his picture, its texels solid.
    #[test]
    fn the_lying_flashlights_pocket_takes_the_fog() {
        let row = |red: u8| [[red, 1, 2, Texel::SOLID], [red, 3, 4, Texel::CLEAR]].concat();
        let his = Picture { width: 2, height: 1, layers: 2, texels: [row(10), row(20)].concat() };
        let cased = Mesh {
            positions: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            materials: vec![material("pictures3d/lamp", 0), material("pictures3d/his", 1)],
            ..Mesh::default()
        };
        let place = MeshName::new("meshes/PLACE.3");
        let mut w = crate::chars::testing::world(crate::chars::testing::data());
        let o = &mut w.chars.on_harry;
        let (design, pick) = (Design::read(&files("flashlight-1-game", "Flashlight")).unwrap(), Pick::parse("flashlight-1-game | Left breast pocket").unwrap());
        o.worn = Some(vec![Worn { item: FLASHLIGHT, design, at: 0, pick, round: 0, made: None }]);
        o.harry_picture = Some(("pictures3d/his".into(), Arc::new(his)));
        o.cased = Some((Arc::new(cased.clone()), bounds_of(&cased)));
        o.lying = vec![(place, Read::In(Arc::new(cased.clone())), None)];
        let handed = Handed::default();
        crate::chars::testing::with_services(std::path::Path::new("/nonexistent"), |s| {
            s.loads.draw_with(Box::new(handed.clone()));
            make_lying(&mut w, s);
        });
        let handed = handed.0.borrow();
        let name = w.chars.on_harry.lying[0].2.clone().flatten().expect("made");
        let mesh: Mesh = engine::named::decode(&handed[name.as_str()]).unwrap();
        assert_eq!(mesh.materials[0], cased.materials[0], "its head is the lamp's own");
        let pocket = &mesh.materials[1];
        assert_ne!(pocket.picture, "pictures3d/his", "a picture of its own");
        assert_eq!(Material { picture: "pictures3d/his".into(), layer: 1, ..pocket.clone() }, cased.materials[1], "drawn as before otherwise");
        let own: Picture = engine::named::decode(&handed[&pocket.picture]).unwrap();
        assert_eq!((own.width, own.height, own.layers, pocket.layer), (2, 1, 1, 0));
        assert_eq!(own.texels, [[20, 1, 2, Texel::SEE_THROUGH], [20, 3, 4, Texel::CLEAR]].concat());
        assert_eq!(w.chars.on_harry.cased.as_ref().unwrap().0.materials, cased.materials, "the item view's as it was");
    }
}
