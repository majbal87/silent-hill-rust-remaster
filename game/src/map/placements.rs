// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The world objects' placements, listed by rule for the grounding's bake at the disc's conversion
//! (app/src/grounding.rs; the owner, Nov 22: "ray tracing will help us to find areas to bake, and then we'll do it"):
//! every object a place's own code can add at a fixed spot, with its mesh and its world place as the game hands it
//! over. Nothing here runs while the game plays, and nothing of the game's rules changes for it.
//!
//! **How** (`list`): each place's own `init_world_objects` and `update_world_objects` run on a world of their own,
//! Harry at points every 10 m over each chunk of the place's grid, and the story flags the code reads at a point
//! answered by a walk (`ways`): from all clear, each way with up to `MOST_FLIPS` of them set, and from all set, each
//! with up to `MOST_FLIPS` clear, each way walked once (the save's own flags are clear; the walk answers them:
//! saves/record.rs `listing_answers`). A way the code stops on (it reads what a lone place's world does not hold) is
//! counted and passed. Each object the code adds is kept with its world place
//! (`objects::object_world`, the drawing's), and its model is found by the game's own rule (`chunks::find_model`:
//! the global library, the chunks near Harry, the items') in the libraries the records hold (`kind_libraries`).
//!
//! What it cannot list, by its nature: an object placed from a script's moving state (a door's slide, an elevator's
//! doors, a chair the story moves), an object shown only by state other than Harry's point and the story flags
//! (an item the inventory holds, an event's step), and a mesh the game makes while playing (the café's flashlight in
//! the owner's pocket). The game logs each still model drawn with no stored bake (gpu::ground's still models).
//!
//! Fixed numbers, ours: Harry's points (every 10 m), the flags a way answers against its first answer at most
//! (`MOST_FLIPS`), and the ways walked at a point at most (`MOST_WAYS`).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use engine::Services;

use super::chunks::{KindLibraries, find_model, items_library, kind_libraries};
use super::objects::{Location, WorldObject, object_world};
use super::{enter, meshes};
use crate::maths::Transform;
use crate::{GameData, World};

/// The story flags a way answers against its rule's first answer at most (from all clear: up to this many set).
const MOST_FLIPS: usize = 3;
/// The ways walked at one of Harry's points at most, from each first answer.
const MOST_WAYS: usize = 1 << 14;
/// Harry's points a side of a chunk (40 m: every 10 m, at the middles).
const POINTS: i32 = 4;
/// A chunk's side (1/4096 metre).
const CHUNK: i32 = 40 * 4096;

/// An object a place's code adds at a fixed spot: its place, its model's name, its mesh and its world place (rotation
/// 4.12, place 1/256 metre, as the game hands it over: `scene_world`), and the tag of its place's chunks.
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub place: &'static str,
    pub model: String,
    pub mesh: String,
    pub world: Transform,
    pub tag: String,
}

impl Placement {
    /// Its world place as the game hands it to the drawing (map/objects.rs `hand_over`).
    pub fn scene_world(&self) -> engine::scene::Transform {
        engine::scene::Transform::from_256ths(self.world.rotation, self.world.translation)
    }
}

/// The listing: the placements, the models no library holds (by place and name), the points whose ways ran past
/// `MOST_WAYS`, and the places whose code stopped on some ways (how many).
#[derive(Debug, Default)]
pub struct Listing {
    pub placements: Vec<Placement>,
    pub unfound: Vec<(&'static str, String)>,
    pub capped: Vec<(&'static str, i32, i32)>,
    pub stopped: Vec<(&'static str, usize)>,
}

/// Every place's placements, its libraries read from the records under `records`.
pub fn list(data: &Arc<GameData>, records: &Path) -> Listing {
    let mut listing = Listing::default();
    let items = items_library(data, records, crate::screens::ITEM_MODELS_FILE);
    let mut kinds: HashMap<usize, Option<KindLibraries>> = HashMap::new();
    let mut known: HashSet<(String, [i32; 12])> = HashSet::new();
    // (A way the code stops on is counted, not told: the panic's own message is quiet while listing.)
    let told = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    with_services(records, |s| {
        for place in crate::maps::places::PLACES {
            if place.init_world_objects.is_none() && place.update_world_objects.is_none() {
                continue;
            }
            let Some(map) = data.maps.map(place.name) else { continue };
            let Ok(kind) = usize::try_from(map.kind) else { continue };
            let libraries = kinds.entry(kind).or_insert_with(|| kind_libraries(data, records, kind, enter::extra_chunk(map.kind)));
            let Some((global, grid, exterior)) = libraries else { continue };
            let tag = data.maps.kinds.get(kind).map(|k| k.tag.clone()).unwrap_or_default();
            let mut unfound: HashSet<String> = HashSet::new();
            let points: Vec<(i32, i32)> = grid
                .iter()
                .flat_map(|&(cx, cz, _)| {
                    (0..POINTS * POINTS).map(move |k| {
                        let (i, j) = (k % POINTS, k / POINTS);
                        (cx * CHUNK + (2 * i + 1) * CHUNK / (2 * POINTS), cz * CHUNK + (2 * j + 1) * CHUNK / (2 * POINTS))
                    })
                })
                .collect();
            let mut stopped = 0;
            for (x, z) in points {
                let (objects, capped, stops) = ways(data, place, x, z, s);
                stopped += stops;
                if capped {
                    listing.capped.push((place.name, x, z));
                }
                for (name, _, world) in objects {
                    let chunks = grid.iter().enumerate().map(|(i, (ax, az, lib))| (i, *ax, *az, lib));
                    let found = find_model(global.as_ref(), chunks, *exterior, items.as_ref(), &name, x, z);
                    let lib = match found {
                        Some((Location::Global, _)) => global.as_ref(),
                        Some((Location::Chunk(i), _)) => grid.get(i).map(|g| &g.2),
                        Some((Location::Items, _)) => items.as_ref(),
                        _ => None,
                    };
                    let (Some(lib), Some((_, number))) = (lib, found) else {
                        unfound.insert(name);
                        continue;
                    };
                    let mesh = meshes::model_mesh(&lib.name, number, 0).as_str().to_string();
                    let at = key(&world);
                    if known.insert((mesh.clone(), at)) {
                        listing.placements.push(Placement { place: place.name, model: name, mesh, world, tag: tag.clone() });
                    }
                }
            }
            if stopped > 0 {
                listing.stopped.push((place.name, stopped));
            }
            let found: HashSet<&str> = listing.placements.iter().filter(|p| p.place == place.name).map(|p| p.model.as_str()).collect();
            let mut unfound: Vec<String> = unfound.into_iter().filter(|n| !found.contains(n.as_str())).collect();
            unfound.sort();
            listing.unfound.extend(unfound.into_iter().map(|n| (place.name, n)));
        }
    });
    std::panic::set_hook(told);
    listing
}

/// A world place's numbers, whole: its rotation's nine and its place's three.
fn key(world: &Transform) -> [i32; 12] {
    let r = world.rotation;
    let t = world.translation;
    [r[0][0], r[0][1], r[0][2], r[1][0], r[1][1], r[1][2], r[2][0], r[2][1], r[2][2], t[0], t[1], t[2]]
}

/// The ways through `place`'s code with Harry at (`x`, `z`): each story flag it reads answered by a rule, from all
/// clear with up to `MOST_FLIPS` of them set, and from all set with up to `MOST_FLIPS` clear (each way once, at most
/// `MOST_WAYS` from each). The objects added on any way, each with its model's name and world place; whether the ways
/// ran past `MOST_WAYS`; how many ways stopped (the code reading what a lone place's world does not hold).
#[allow(clippy::type_complexity)]
fn ways(data: &Arc<GameData>, place: &'static crate::maps::places::Place, x: i32, z: i32, s: &mut Services<'_>) -> (Vec<(String, WorldObject, Transform)>, bool, usize) {
    #[derive(Default)]
    struct Walk {
        answers: Vec<bool>,
        made: Vec<bool>,
        read: HashMap<i32, bool>,
    }
    let mut out: Vec<(String, WorldObject, Transform)> = Vec::new();
    let (mut capped, mut stopped) = (false, 0);
    for default in [false, true] {
        let mut to_walk = vec![Vec::<bool>::new()];
        let mut walked = 0;
        while let Some(answers) = to_walk.pop() {
            if walked == MOST_WAYS {
                capped = true;
                break;
            }
            walked += 1;
            let flips = answers.iter().filter(|&&a| a != default).count();
            let walk = Rc::new(RefCell::new(Walk { answers, ..Walk::default() }));
            let asked = Rc::clone(&walk);
            let answer = Box::new(move |flag: i32| {
                let mut w = asked.borrow_mut();
                if let Some(&a) = w.read.get(&flag) {
                    return a;
                }
                let a = w.answers.get(w.made.len()).copied().unwrap_or(default);
                w.made.push(a);
                w.read.insert(flag, a);
                a
            });
            let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                crate::saves::record::listing_answers(answer, || {
                    let mut w = World::new(Arc::clone(data));
                    w.map.name = place.name.to_string();
                    crate::maps::start_state(&mut w);
                    w.harry.position = [x, 0, z];
                    crate::maps::init_world_objects(&mut w, s);
                    // Every model taken as found, so each object the code adds is kept (where it is found is asked
                    // after, by the game's rule).
                    for m in &mut w.map.objects.models {
                        m.location = Location::Global;
                    }
                    crate::maps::update_world_objects(&mut w, s);
                    w.map.objects.frame.iter().map(|o| (w.map.objects.models[o.model].name.clone(), *o, object_world(&w, o))).collect::<Vec<_>>()
                })
            }));
            let walk = walk.borrow();
            if flips < MOST_FLIPS {
                for i in walk.answers.len().min(walk.made.len())..walk.made.len() {
                    let mut next = walk.made[..i].to_vec();
                    next.push(!default);
                    to_walk.push(next);
                }
            }
            let Ok(objects) = run else {
                stopped += 1;
                continue;
            };
            let at = |o: &WorldObject| (o.x, o.y, o.z, o.pitch, o.heading, o.roll);
            for o in objects {
                if !out.iter().any(|(n, x, _)| *n == o.0 && at(x) == at(&o.1)) {
                    out.push(o);
                }
            }
        }
    }
    (out, capped, stopped)
}

/// Services for the listing on the records under `records` (no window, no sound, no settings, no saves).
fn with_services<R>(records: &Path, f: impl FnOnce(&mut Services<'_>) -> R) -> R {
    let mut pace = engine::pace::Pace::new();
    let mut loads = engine::loads::Loads::new(records);
    let mut canvas = engine::draw2d::Canvas::new(crate::FIRST_SCREEN);
    let mut textures = engine::draw2d::Textures::new();
    let mut settings = engine::settings::Settings::open(Path::new("/nonexistent/settings.txt"));
    let mut saves = engine::save_files::Saves::none();
    let mut scene = engine::scene::Frame::default();
    let mut s = Services {
        pace: &mut pace,
        loads: &mut loads,
        canvas: &mut canvas,
        textures: &mut textures,
        scene: &mut scene,
        mixer: None,
        settings: &mut settings,
        saves: &mut saves,
    };
    f(&mut s)
}
