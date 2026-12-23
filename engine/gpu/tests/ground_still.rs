// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! A still model's grounding, baked as the disc's conversion bakes it and laid while playing (gpu::ground's still
//! models): a box standing on a floor darkens the floor round it the step it is drawn standing still, and the step it
//! is taken the floor is back to the room's own, pixel for pixel; back where it stood, it is grounded again at once.
//!
//! These tests need a graphics card. Without one each fails and says so: nothing passes unchecked.
//! With `ENGINE_GPU_PICTURES=<folder>` set, the pictures drawn are also saved there as PNG files to look at.

use std::path::{Path, PathBuf};
use std::time::Duration;

use engine::assets::{Material, Mesh, MeshPart, Picture};
use engine::scene::{Blend, Camera, Frame, Id, Look, MeshName, Model, Room, Transform};
use gpu::ground::{Baker, PlacementGround, placement_file, room_file, write_placement, write_room};
use gpu::{Gpu, Offscreen, Renderer};

const W: u32 = 160;
const H: u32 = 112;

/// A mesh of quads (each four corners: top left, top right, bottom left, bottom right, and its facing), white.
fn quads(faces: &[([[f32; 3]; 4], [f32; 3])]) -> Mesh {
    let material = Material { picture: "pictures3d/white".into(), layer: 0, blend: Blend::Opaque, see_through: false, dither: false, ordered_at: 0.0, flat: false };
    let mut m = Mesh { materials: vec![material], ..Mesh::default() };
    for (i, (corners, n)) in faces.iter().enumerate() {
        let base = (i * 4) as u32;
        for (k, c) in corners.iter().enumerate() {
            m.positions.extend_from_slice(c);
            m.normals.extend_from_slice(n);
            m.places.extend_from_slice(&[[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]][k]);
            m.colours.extend_from_slice(&[128, 128, 128, 255]);
            m.bones.push(0);
        }
        // (A quad as the disc's conversion writes one: its two triangles sharing their second and third corners.)
        m.indices.extend([0, 1, 2, 2, 1, 3].map(|k| base + k));
        m.parts.push(MeshPart { material: 0, first: (i * 6) as u32, count: 6, group: 0, behind: 0 });
    }
    // (Its bounds, as the conversion writes them.)
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in m.positions.chunks_exact(3) {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    m.bounds = [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]];
    m
}

/// The floor: 6 m square at y = 1 (world up is -y), from z 2 to 8.
fn floor() -> Mesh {
    quads(&[([[-3.0, 1.0, 8.0], [3.0, 1.0, 8.0], [-3.0, 1.0, 2.0], [3.0, 1.0, 2.0]], [0.0, -1.0, 0.0])])
}

/// A box 40 cm a side standing on its own origin (from y 0 up to -0.4): its top and four sides.
fn a_box() -> Mesh {
    let (a, t) = (0.2, -0.4);
    quads(&[
        ([[-a, t, a], [a, t, a], [-a, t, -a], [a, t, -a]], [0.0, -1.0, 0.0]),
        ([[-a, t, -a], [a, t, -a], [-a, 0.0, -a], [a, 0.0, -a]], [0.0, 0.0, -1.0]),
        ([[a, t, a], [-a, t, a], [a, 0.0, a], [-a, 0.0, a]], [0.0, 0.0, 1.0]),
        ([[-a, t, a], [-a, t, -a], [-a, 0.0, a], [-a, 0.0, -a]], [-1.0, 0.0, 0.0]),
        ([[a, t, -a], [a, t, a], [a, 0.0, -a], [a, 0.0, a]], [1.0, 0.0, 0.0]),
    ])
}

/// A table's top: 1 m square at y = 1, from x -0.5 to 0.5 and z 4 to 5.
fn a_table() -> Mesh {
    quads(&[([[-0.5, 1.0, 5.0], [0.5, 1.0, 5.0], [-0.5, 1.0, 4.0], [0.5, 1.0, 4.0]], [0.0, -1.0, 0.0])])
}

/// A card 10 cm square lying flat 2 cm over its own origin (a paper, a save notebook's floating page).
fn a_card() -> Mesh {
    a_card_over(0.02)
}

/// A card 10 cm square lying flat `over` metres over its own origin.
fn a_card_over(over: f32) -> Mesh {
    let (a, t) = (0.05, -over);
    quads(&[([[-a, t, a], [a, t, a], [-a, t, -a], [a, t, -a]], [0.0, -1.0, 0.0])])
}

/// A book 10 cm square and 2 cm thick resting on its own origin: its top and four sides.
fn a_book() -> Mesh {
    let (a, t) = (0.05, -0.02);
    quads(&[
        ([[-a, t, a], [a, t, a], [-a, t, -a], [a, t, -a]], [0.0, -1.0, 0.0]),
        ([[-a, t, -a], [a, t, -a], [-a, 0.0, -a], [a, 0.0, -a]], [0.0, 0.0, -1.0]),
        ([[a, t, a], [-a, t, a], [a, 0.0, a], [-a, 0.0, a]], [0.0, 0.0, 1.0]),
        ([[-a, t, a], [-a, t, -a], [-a, 0.0, a], [-a, 0.0, -a]], [-1.0, 0.0, 0.0]),
        ([[a, t, -a], [a, t, a], [a, 0.0, -a], [a, 0.0, a]], [1.0, 0.0, 0.0]),
    ])
}

fn at(x: f32, y: f32, z: f32) -> Transform {
    Transform { translation: [x, y, z], ..Transform::IDENTITY }
}

/// The records of the scene, and its grounding baked as the disc's conversion bakes it: the floor's, then the box's
/// standing at `box_at`.
fn records(name: &str, box_at: Transform) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("engine-gpu-ground-still-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    engine::named::write_record(&dir, "floor", &mut floor()).unwrap();
    engine::named::write_record(&dir, "box", &mut a_box()).unwrap();
    let mut white = Picture { width: 1, height: 1, layers: 1, texels: vec![255, 255, 255, engine::draw2d::Texel::SOLID] };
    engine::named::write_record(&dir, "white", &mut white).unwrap();
    let mut baker = Baker::new(&dir).unwrap_or_else(|e| panic!("NO GRAPHICS CARD: {e}"));
    let room = baker.bake(("meshes/floor", Transform::IDENTITY), &[], 1.5, Duration::from_secs(30), &[]).expect("the floor baked");
    write_room(&room_file(&dir, "meshes/floor"), &room).unwrap();
    let placed = baker.bake_placement(("meshes/box", box_at), &[("meshes/floor", Transform::IDENTITY)], 1.5, Duration::from_secs(30), &[]).expect("the box baked");
    assert!(!placed.rooms.is_empty(), "the box darkens the floor");
    write_placement(&placement_file(&dir, "meshes/box", &box_at), "meshes/box", &box_at, &placed).unwrap();
    dir
}

/// A renderer reading `dir`, its grounding on and shown alone.
fn renderer(dir: &Path) -> Renderer {
    let gpu = Gpu::headless().unwrap_or_else(|e| panic!("NO GRAPHICS CARD: {e}"));
    let mut r = Renderer::new(gpu, Some(dir));
    let mut looks = engine::looks::Looks::default();
    for (k, v) in [("grounding", "on"), ("grounding.show", "on")] {
        looks.general.set(k, v).unwrap();
    }
    r.set_looks(looks);
    r
}

/// Step `step`: the camera looking down onto the floor from above its near edge, the floor, and the box when given.
fn frame(step: u64, boxed: Option<Transform>) -> Frame {
    let tilt = 0.5f32;
    let (s, c) = tilt.sin_cos();
    let camera = Camera { world: Transform { rotation: [[1.0, 0.0, 0.0], [0.0, c, s], [0.0, -s, c]], translation: [0.0, -1.0, 0.0] }, distance: 224.0, screen: [320.0, 224.0], cut: false };
    let mut f = Frame { camera, screen_effects: true, ..Frame::default() };
    f.place = "test".into();
    f.clock.step = step;
    f.rooms.push(Room { id: Id(1), mesh: MeshName::new("meshes/floor"), world: Transform::IDENTITY, groups: vec![0] });
    if let Some(world) = boxed {
        f.models.push(Model { id: Id(2), mesh: MeshName::new("meshes/box"), world, look: Look::default(), cut: false });
    }
    f
}

fn draw(r: &mut Renderer, f: &Frame, name: &str) -> Vec<u8> {
    let out = Offscreen::new(r.gpu(), W, H, wgpu::TextureFormat::Rgba8UnormSrgb);
    r.draw(f, None, &out.output());
    let bytes = out.read(r.gpu());
    if let Some(dir) = std::env::var_os("ENGINE_GPU_PICTURES") {
        let file = std::fs::File::create(PathBuf::from(dir).join(format!("{name}.png"))).expect("picture file");
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), W, H);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().unwrap().write_image_data(&bytes).unwrap();
    }
    bytes
}

/// Pixels that differ between two pictures.
fn differ(a: &[u8], b: &[u8]) -> usize {
    a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(x, y)| x != y).count()
}

#[test]
fn a_still_model_taken_takes_its_grounding_the_same_step() {
    let box_at = at(0.3, 1.0, 4.5);
    let dir = records("taken", box_at);
    // The floor alone, drawn by a renderer that never saw the box: the room's own grounding.
    let mut alone = renderer(&dir);
    let _ = draw(&mut alone, &frame(1, None), "alone-0");
    assert!(alone.wait_for_records(Duration::from_secs(20)));
    let floor_alone = draw(&mut alone, &frame(2, None), "alone");

    let mut r = renderer(&dir);
    // Steps 1 and 2: the box drawn (its mesh and the floor's bake come in), standing still from step 2 on.
    let _ = draw(&mut r, &frame(1, Some(box_at)), "box-1");
    assert!(r.wait_for_records(Duration::from_secs(20)));
    let first = draw(&mut r, &frame(2, Some(box_at)), "box-2");
    // (Its file read off the drawing's thread, then laid.)
    let mut stood = first.clone();
    for step in 3..40 {
        stood = draw(&mut r, &frame(step, Some(box_at)), "box-standing");
        if differ(&stood, &first) > 0 {
            println!("first sight: laid at step {step}, drawn ungrounded from step 2");
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // The floor round the box darker than the floor alone (its contact), beyond the box's own pixels.
    let darker = stood
        .chunks_exact(4)
        .zip(floor_alone.chunks_exact(4))
        .filter(|(a, b)| a[0] + 8 < b[0])
        .count();
    assert!(darker > 30, "the box grounds the floor round it: {darker} pixels darker");
    // Taken: the very next step the picture is the floor alone, pixel for pixel.
    let taken = draw(&mut r, &frame(40, None), "taken");
    assert_eq!(differ(&taken, &floor_alone), 0, "the step it is taken, nothing of its grounding is left");
    // Back where it stood: grounded again the step it is drawn (what was laid for it kept).
    let back = draw(&mut r, &frame(41, Some(box_at)), "back");
    assert_eq!(differ(&back, &stood), 0, "back where it stood, grounded as before at once");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_floor_under_a_book_takes_its_seen_neighbours_value_under_a_card_its_own_dark() {
    // The floor under a book resting on it is closed in (every way out meets the book from behind, near enough to
    // leave it nearly dark, along the floor too): never seen, it takes its seen neighbours' value, never the dark within
    // (the dark would be read between texels onto the floor round the book's foot, a halo). Under a card lying 2 cm over
    // it the slot under the card's edge is a way out: the floor there is seen through it and keeps its dark, as the
    // ray-traced picture has it (a save notebook's frame over its table).
    let dir = std::env::temp_dir().join(format!("engine-gpu-ground-card-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    engine::named::write_record(&dir, "floor", &mut floor()).unwrap();
    engine::named::write_record(&dir, "card", &mut a_card()).unwrap();
    engine::named::write_record(&dir, "book", &mut a_book()).unwrap();
    let mut white = Picture { width: 1, height: 1, layers: 1, texels: vec![255, 255, 255, engine::draw2d::Texel::SOLID] };
    engine::named::write_record(&dir, "white", &mut white).unwrap();
    let mut baker = Baker::new(&dir).unwrap_or_else(|e| panic!("NO GRAPHICS CARD: {e}"));
    let floor = [("meshes/floor", Transform::IDENTITY)];
    let mut most = |name: &str| {
        let placed = baker.bake_placement((name, at(0.3, 1.0, 4.5)), &floor, 1.5, Duration::from_secs(30), &[]).expect("baked");
        assert!(!placed.rooms.is_empty(), "{name} darkens the floor");
        placed.rooms.iter().flat_map(|r| r.take.iter().step_by(2).copied()).max().unwrap_or(0)
    };
    let book = most("meshes/book");
    assert!(book < 230, "the floor under the book keeps the dark within: a take of {book}");
    let card = most("meshes/card");
    assert!(card > 230, "the floor under the card, seen through the slot, loses its dark: a take of {card}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_card_lying_a_little_over_a_table_charts_it_finer() {
    // A card 1.2 cm over a table: the table under it is seen through the slot at its edge, dark, a band about as wide
    // as the slot is high, so the table is charted at a quarter of that (3 mm, 334 texels over its metre), past a
    // chart's side for the rooms; 3 cm over it a quarter is coarser than the card's own texel, which the table keeps
    // (5 mm).
    let dir = std::env::temp_dir().join(format!("engine-gpu-ground-slot-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    engine::named::write_record(&dir, "table", &mut a_table()).unwrap();
    engine::named::write_record(&dir, "high", &mut a_card_over(0.012)).unwrap();
    engine::named::write_record(&dir, "low", &mut a_card_over(0.03)).unwrap();
    let mut white = Picture { width: 1, height: 1, layers: 1, texels: vec![255, 255, 255, engine::draw2d::Texel::SOLID] };
    engine::named::write_record(&dir, "white", &mut white).unwrap();
    let mut baker = Baker::new(&dir).unwrap_or_else(|e| panic!("NO GRAPHICS CARD: {e}"));
    let table = [("meshes/table", Transform::IDENTITY)];
    let mut size = |name: &str| {
        let placed = baker.bake_placement((name, at(0.0, 1.0, 4.5)), &table, 1.5, Duration::from_secs(30), &[]).expect("baked");
        placed.rooms.iter().find(|r| r.room == "meshes/table" && r.face == 0).map(|r| r.size)
    };
    assert_eq!(size("meshes/high"), Some([334, 334]), "the table under the card 1.2 cm over it at 3 mm");
    assert_eq!(size("meshes/low"), Some([200, 200]), "the table under the card 3 cm over it at the card's 5 mm");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn still_models_of_different_sizes_chart_a_face_they_both_darken_alike() {
    // A box and a card on one table: each would chart the table again at its own texel (the box's side over 24, the
    // card's 5 mm), but while playing their takes of it are laid together texel by texel, so the table is charted at
    // the finer for both (`Baker::stands`, every placement before the bakes).
    let dir = std::env::temp_dir().join(format!("engine-gpu-ground-table-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    engine::named::write_record(&dir, "table", &mut a_table()).unwrap();
    engine::named::write_record(&dir, "box", &mut a_box()).unwrap();
    engine::named::write_record(&dir, "card", &mut a_card()).unwrap();
    let mut white = Picture { width: 1, height: 1, layers: 1, texels: vec![255, 255, 255, engine::draw2d::Texel::SOLID] };
    engine::named::write_record(&dir, "white", &mut white).unwrap();
    let mut baker = Baker::new(&dir).unwrap_or_else(|e| panic!("NO GRAPHICS CARD: {e}"));
    let table = [("meshes/table", Transform::IDENTITY)];
    let (box_at, card_at) = (at(-0.2, 1.0, 4.5), at(0.3, 1.0, 4.5));
    for (name, world) in [("meshes/box", box_at), ("meshes/card", card_at)] {
        assert!(baker.stands((name, world), &table, 1.5, Duration::from_secs(30)), "{name} stands");
    }
    let boxed = baker.bake_placement(("meshes/box", box_at), &table, 1.5, Duration::from_secs(30), &[]).expect("the box baked");
    let carded = baker.bake_placement(("meshes/card", card_at), &table, 1.5, Duration::from_secs(30), &[]).expect("the card baked");
    let size = |p: &PlacementGround| p.rooms.iter().find(|r| r.room == "meshes/table" && r.face == 0).map(|r| r.size);
    assert!(size(&boxed).is_some(), "the box darkens the table");
    assert_eq!(size(&boxed), size(&carded), "the table charted alike for the box and the card");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The records of two rooms side by side, each a floor with a wall darkening it, and their grounding baked.
fn two_rooms(name: &str) -> PathBuf {
    // (A floor 3 m wide from z 2 to 8, and a wall 2 m high along its outer edge, facing it.)
    let room = |side: f32| {
        let (inner, outer) = (0.1 * side, 3.0 * side);
        let (a, b) = if side < 0.0 { (outer, inner) } else { (inner, outer) };
        let wall = if side < 0.0 {
            ([[outer, -1.0, 2.0], [outer, -1.0, 8.0], [outer, 1.0, 2.0], [outer, 1.0, 8.0]], [1.0, 0.0, 0.0])
        } else {
            ([[outer, -1.0, 8.0], [outer, -1.0, 2.0], [outer, 1.0, 8.0], [outer, 1.0, 2.0]], [-1.0, 0.0, 0.0])
        };
        quads(&[([[a, 1.0, 8.0], [b, 1.0, 8.0], [a, 1.0, 2.0], [b, 1.0, 2.0]], [0.0, -1.0, 0.0]), wall])
    };
    let dir = std::env::temp_dir().join(format!("engine-gpu-ground-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    engine::named::write_record(&dir, "left", &mut room(-1.0)).unwrap();
    engine::named::write_record(&dir, "right", &mut room(1.0)).unwrap();
    let mut white = Picture { width: 1, height: 1, layers: 1, texels: vec![255, 255, 255, engine::draw2d::Texel::SOLID] };
    engine::named::write_record(&dir, "white", &mut white).unwrap();
    let mut baker = Baker::new(&dir).unwrap_or_else(|e| panic!("NO GRAPHICS CARD: {e}"));
    for name in ["meshes/left", "meshes/right"] {
        let baked = baker.bake((name, Transform::IDENTITY), &[], 1.5, Duration::from_secs(30), &[]).expect("baked");
        write_room(&room_file(&dir, name), &baked).unwrap();
    }
    dir
}

/// The two rooms of `two_rooms`, drawn.
fn both() -> Frame {
    let mut f = frame(1, None);
    f.rooms.clear();
    for (id, name) in [(1, "meshes/left"), (2, "meshes/right")] {
        f.rooms.push(Room { id: Id(id), mesh: MeshName::new(name), world: Transform::IDENTITY, groups: vec![0] });
    }
    f
}

/// A picture is whole only once its rooms' grounding is laid (the Brightness screen's small pictures are drawn again
/// until whole: app previews.rs). Two rooms, each a floor with a wall darkening it; Grounding switched on after the
/// records came in (Options, then Brightness), its looks made aside as the window's are: the grounding's store lays one
/// room a picture, so the first picture with it is not whole. Drawn again until whole, it is the picture of a renderer
/// that waited for every record and the grounding.
#[test]
fn a_picture_is_whole_only_once_its_grounding_is_laid() {
    let dir = two_rooms("whole");
    let scene = both;
    let mut waited = renderer(&dir);
    let _ = draw(&mut waited, &scene(), "whole-waited-0");
    assert!(waited.wait_for_records(Duration::from_secs(20)));
    let grounded = draw(&mut waited, &scene(), "whole-waited");
    // Grounding off: drawn until every record is in.
    let gpu = Gpu::headless().unwrap_or_else(|e| panic!("NO GRAPHICS CARD: {e}"));
    let mut r = Renderer::new(gpu, Some(&dir));
    let plain = loop {
        let d = draw(&mut r, &scene(), "whole-off");
        if r.stats().left_out == 0 {
            break d;
        }
        r.resources.wait(Duration::from_millis(50));
    };
    assert!(differ(&plain, &grounded) > 30, "the walls ground the floors: {} pixels", differ(&plain, &grounded));
    // Grounding on, its looks' pipelines made aside as the window's are: drawn again until whole.
    r.set_looks_aside(true);
    let mut looks = engine::looks::Looks::default();
    for (k, v) in [("grounding", "on"), ("grounding.show", "on")] {
        looks.general.set(k, v).unwrap();
    }
    r.set_looks(looks);
    let started = std::time::Instant::now();
    let mut picture = draw(&mut r, &scene(), "whole-first");
    let mut draws = 1;
    while !r.drawn_whole() {
        assert!(started.elapsed() < Duration::from_secs(40), "never whole");
        picture = draw(&mut r, &scene(), "whole-again");
        draws += 1;
    }
    println!("whole after {draws} pictures");
    assert_eq!(differ(&picture, &grounded), 0, "whole: both rooms' grounding laid");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A room whose mesh the game loaded before it is shown stands with its grounding in its first picture, both of two
/// rooms shown at once (a hard cut): its bake is read with its mesh (gpu::ground `ahead`), not from its first picture on.
#[test]
fn a_room_loaded_before_it_is_shown_comes_with_its_grounding() {
    let dir = two_rooms("ahead");
    let mut waited = renderer(&dir);
    let _ = draw(&mut waited, &both(), "ahead-waited-0");
    assert!(waited.wait_for_records(Duration::from_secs(20)));
    let grounded = draw(&mut waited, &both(), "ahead-waited");
    let mut r = renderer(&dir);
    // (The black pictures before the place is shown.)
    let mut black = frame(0, None);
    black.rooms.clear();
    let _ = draw(&mut r, &black, "ahead-black");
    // The game's loads, as its step boundary has them in.
    let loads = r.resources.reader().expect("the records' reader");
    for name in ["meshes/left", "meshes/right"] {
        engine::loads::Drawing::ask(&loads, name);
    }
    engine::loads::Drawing::settle(&loads, Duration::from_secs(20));
    let _ = draw(&mut r, &black, "ahead-black-2");
    assert!(r.wait_for_ground_in(Duration::from_secs(20)), "the bakes are in");
    let first = draw(&mut r, &both(), "ahead-first");
    assert_eq!(r.stats().left_out, 0, "their meshes are in");
    assert_eq!(differ(&first, &grounded), 0, "the first picture has both rooms' grounding");
    assert!(r.drawn_whole());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A thing standing on a room loaded before it is shown has its grounding in the first picture that knows it stands still
/// (its second game step): its own shade and the floor's round it are worked with the room, not from that picture on.
#[test]
fn a_still_model_of_a_room_loaded_before_it_is_shown_has_its_grounding_once_it_is_still() {
    let stand = at(0.4, 1.0, 4.2);
    let dir = records("ahead", stand);
    let mut waited = renderer(&dir);
    // (Its records in, then its grounding.)
    for step in 1..3 {
        let _ = draw(&mut waited, &frame(step, Some(stand)), "still-ahead-waited-0");
        assert!(waited.wait_for_records(Duration::from_secs(20)));
    }
    let grounded = draw(&mut waited, &frame(3, Some(stand)), "still-ahead-waited");
    let mut r = renderer(&dir);
    let mut black = frame(0, None);
    black.rooms.clear();
    let _ = draw(&mut r, &black, "still-ahead-black");
    let loads = r.resources.reader().expect("the records' reader");
    for name in ["meshes/floor", "meshes/box"] {
        engine::loads::Drawing::ask(&loads, name);
    }
    engine::loads::Drawing::settle(&loads, Duration::from_secs(20));
    let _ = draw(&mut r, &black, "still-ahead-black-2");
    assert!(r.wait_for_ground_in(Duration::from_secs(20)), "the bakes are in");
    let seen = draw(&mut r, &frame(1, Some(stand)), "still-ahead-first");
    assert_eq!(r.stats().left_out, 0, "their meshes are in");
    assert!(differ(&seen, &grounded) > 30, "the box grounds the floor: {} pixels", differ(&seen, &grounded));
    let first = draw(&mut r, &frame(2, Some(stand)), "still-ahead-second");
    assert_eq!(differ(&first, &grounded), 0, "the second step's picture has the floor's grounding and the box's");
    // Taken away, the floor is its own again.
    let mut floor = renderer(&dir);
    let _ = draw(&mut floor, &frame(1, None), "still-ahead-floor-0");
    assert!(floor.wait_for_records(Duration::from_secs(20)));
    let alone = draw(&mut floor, &frame(2, None), "still-ahead-floor");
    assert_eq!(differ(&draw(&mut r, &frame(3, None), "still-ahead-taken"), &alone), 0, "nothing of it left");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A box open at the top, seen from inside: its bottom at y = 1, `side` metres square, its walls `high`; round it, at
/// the walls' top, level ground (0.4 m wide a side).
fn a_hollow(side: f32, high: f32) -> Mesh {
    let (a, z, o, t) = (side / 2.0, 4.5, side / 2.0 + 0.4, 1.0 - high);
    let up = [0.0, -1.0, 0.0];
    let level = |x0: f32, x1: f32, z0: f32, z1: f32, y: f32| ([[x0, y, z1], [x1, y, z1], [x0, y, z0], [x1, y, z0]], up);
    quads(&[
        level(-a, a, z - a, z + a, 1.0),
        ([[-a, t, z + a], [a, t, z + a], [-a, 1.0, z + a], [a, 1.0, z + a]], [0.0, 0.0, -1.0]),
        ([[a, t, z - a], [-a, t, z - a], [a, 1.0, z - a], [-a, 1.0, z - a]], [0.0, 0.0, 1.0]),
        ([[-a, t, z - a], [-a, t, z + a], [-a, 1.0, z - a], [-a, 1.0, z + a]], [1.0, 0.0, 0.0]),
        ([[a, t, z + a], [a, t, z - a], [a, 1.0, z + a], [a, 1.0, z - a]], [-1.0, 0.0, 0.0]),
        level(-o, -a, z - o, z + o, t),
        level(a, o, z - o, z + o, t),
        level(-a, a, z - o, z - a, t),
        level(-a, a, z + a, z + o, t),
    ])
}

/// A thing that must be found, lying in a hollow, keeps being seen under the grounding (gpu::ground's still models,
/// `keeps`; the owner, Dec 22, 2026), its own pixels alone made lighter and its shade's shape kept; out in the open it is
/// drawn as baked, as is a thing the game does not say so of. By the settings as they are: another way or strength set
/// while playing is as if it had been so from the start.
#[test]
fn a_thing_that_must_be_found_keeps_being_seen() {
    const SEEN: f32 = 0.65;
    let dir = std::env::temp_dir().join(format!("engine-gpu-ground-seen-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    engine::named::write_record(&dir, "hollow", &mut a_hollow(0.3, 0.3)).unwrap();
    engine::named::write_record(&dir, "book", &mut a_book()).unwrap();
    let mut white = Picture { width: 1, height: 1, layers: 1, texels: vec![255, 255, 255, engine::draw2d::Texel::SOLID] };
    engine::named::write_record(&dir, "white", &mut white).unwrap();
    let mut baker = Baker::new(&dir).unwrap_or_else(|e| panic!("NO GRAPHICS CARD: {e}"));
    let (within, open) = (at(0.02, 1.0, 4.48), at(0.35, 0.7, 4.48));
    let baked = baker.bake(("meshes/hollow", Transform::IDENTITY), &[], 1.5, Duration::from_secs(30), &[]).expect("the room baked");
    write_room(&room_file(&dir, "meshes/hollow"), &baked).unwrap();
    for world in [within, open] {
        let placed = baker.bake_placement(("meshes/book", world), &[("meshes/hollow", Transform::IDENTITY)], 1.5, Duration::from_secs(30), &[]).expect("baked");
        write_placement(&placement_file(&dir, "meshes/book", &world), "meshes/book", &world, &placed).unwrap();
    }
    // Seen from straight above, near enough for the book to be some hundred pixels.
    let seen = |step: u64, world: Transform, kept_seen: bool| {
        let mut f = frame(step, None);
        let down = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]];
        f.camera.world = Transform { rotation: down, translation: [world.translation[0], 0.3, world.translation[2]] };
        f.rooms[0].mesh = MeshName::new("meshes/hollow");
        f.models.push(Model { id: Id(2), mesh: MeshName::new("meshes/book"), world, look: Look { kept_seen, ..Look::default() }, cut: false });
        f
    };
    let looks = |way: &str, strength: &str, sky: &str| {
        let mut l = engine::looks::Looks::default();
        for (k, v) in [("grounding", "on"), ("grounding.show", "on"), ("grounding.way", way), ("grounding.strength", strength), ("grounding.light", strength), ("grounding.sky", sky)] {
            l.general.set(k, v).unwrap();
        }
        l
    };
    let drawn = |set: &engine::looks::Looks, world: Transform, kept_seen: bool| {
        let mut r = renderer(&dir);
        r.set_looks(set.clone());
        // (Its records in, then its grounding.)
        for step in [1, 2] {
            let _ = draw(&mut r, &seen(step, world, kept_seen), "seen-0");
            assert!(r.wait_for_records(Duration::from_secs(20)));
        }
        let p = draw(&mut r, &seen(3, world, kept_seen), &format!("seen-{kept_seen}"));
        (r, p)
    };
    // The open ground's grey: all of its light left.
    let whole = drawn(&looks("original", "0", "55"), within, false).1.chunks_exact(4).map(|p| f32::from(p[0])).fold(0.0, f32::max);
    for (way, strength, sky) in [("original", "200", "55"), ("contact", "200", "55"), ("original", "300", "100"), ("contact", "300", "100")] {
        let set = looks(way, strength, sky);
        let (_, as_baked) = drawn(&set, within, false);
        let (_, kept) = drawn(&set, within, true);
        // Its own pixels: the camera is over its middle, 0.68 m from its top.
        let half = (0.05 / 0.68 * 224.0 * H as f32 / 224.0) as usize;
        let own = |i: usize| (i % W as usize).abs_diff(W as usize / 2) <= half + 1 && (i / W as usize).abs_diff(H as usize / 2) <= half + 1;
        let pairs: Vec<(usize, u8, u8)> = as_baked.chunks_exact(4).zip(kept.chunks_exact(4)).enumerate().map(|(i, (a, b))| (i, a[0], b[0])).collect();
        let changed: Vec<_> = pairs.iter().filter(|p| p.1 != p.2).collect();
        assert!(changed.len() > 100 && changed.iter().all(|p| own(p.0) && p.2 > p.1), "{way} {strength}: {} pixels changed, all its own, all lighter", changed.len());
        // (Only its top is seen from above, the better lit half of it and a little more.)
        let mut left: Vec<f32> = pairs.iter().filter(|p| (p.0 % W as usize).abs_diff(W as usize / 2) < half && (p.0 / W as usize).abs_diff(H as usize / 2) < half).map(|p| f32::from(p.2) / whole).collect();
        left.sort_by(|a, b| b.total_cmp(a));
        let mean = left.iter().sum::<f32>() / left.len() as f32;
        println!("{way} {strength} sky {sky}: {} pixels, the top keeps {mean:.3} of its light", changed.len());
        assert!((SEEN - 0.03..SEEN + 0.06).contains(&mean), "{way} {strength}: the top keeps {mean} of its light");
        // The shade's shape: what was darker is not lighter now.
        let mut by_light: Vec<_> = changed.iter().map(|p| (p.1, p.2)).collect();
        by_light.sort();
        assert!(by_light.windows(2).all(|p| p[0].0 == p[1].0 || p[1].1 + 1 >= p[0].1), "{way} {strength}: the shade keeps its shape");
    }
    // Grounding so light that the book keeps more than that by itself, and the book out in the open: as baked.
    let set = looks("original", "200", "55");
    for (set, world, what) in [(looks("original", "30", "55"), within, "a light grounding"), (set.clone(), open, "the open")] {
        assert_eq!(differ(&drawn(&set, world, false).1, &drawn(&set, world, true).1), 0, "in {what} it keeps its light by itself: as baked");
    }
    // The settings changed while it stands there: the next picture is as if they had been so.
    let (mut r, first) = drawn(&set, within, true);
    for (way, strength, sky) in [("contact", "200", "55"), ("original", "300", "100"), ("original", "30", "55"), ("original", "200", "55")] {
        let set = looks(way, strength, sky);
        r.set_looks(set.clone());
        let now = draw(&mut r, &seen(4, within, true), "seen-changed");
        assert_eq!(differ(&now, &drawn(&set, within, true).1), 0, "{way} {strength} set while it stands there");
    }
    assert_eq!(differ(&draw(&mut r, &seen(5, within, true), "seen-back"), &first), 0, "the settings back");
    let _ = std::fs::remove_dir_all(&dir);
}
