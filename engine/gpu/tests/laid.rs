// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! Faces laid on a surface (docs/notes/coplanar-faces.md) as the card draws them: lit where they are seen, whole however
//! near the camera comes, over their wall with their corners snapped, and shaded as their wall is.
//!
//! These tests need a graphics card. Without one each fails and says so: nothing passes unchecked.
//! With `ENGINE_GPU_PICTURES=<folder>` set, the pictures drawn are also saved there as PNG files to look at.

use std::path::PathBuf;

use engine::assets::{Material, Mesh, MeshPart, Picture};
use engine::scene::{Blend, Camera, Environment, Fog, Frame, Id, Light, LightKind, MeshName, Room, Transform};
use gpu::{Gpu, Offscreen, Renderer};

const W: u32 = 320;
const H: u32 = 240;

/// An upright square facing -z, `half` metres to each side of (`x`, `y`) at `z`: its picture, its layer's place.
struct Square {
    x: f32,
    y: f32,
    z: f32,
    half: f32,
    picture: &'static str,
    behind: u8,
}

/// A mesh of `squares`, each a quad of a part of its own, as the disc's conversion writes them.
fn mesh(squares: &[Square]) -> Mesh {
    let mut m = Mesh::default();
    for (i, s) in squares.iter().enumerate() {
        m.materials.push(Material { picture: format!("pictures3d/{}", s.picture), layer: 0, blend: Blend::Opaque, see_through: false, dither: false, ordered_at: 0.0, flat: false });
        for (k, [a, b]) in [[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]].into_iter().enumerate() {
            m.positions.extend([s.x + a * s.half, s.y + b * s.half, s.z]);
            m.normals.extend([0.0, 0.0, -1.0]);
            m.places.extend([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]][k]);
            m.colours.extend([128, 128, 128, 255]);
            m.bones.push(0);
        }
        let c = i as u32 * 4;
        m.indices.extend([c, c + 1, c + 2, c + 2, c + 1, c + 3]);
        m.parts.push(MeshPart { material: i as u32, first: i as u32 * 6, count: 6, group: 0, behind: s.behind });
    }
    let of = |k: usize| m.positions.iter().skip(k).step_by(3).copied();
    let (lo, hi) = ([0, 1, 2].map(|k| of(k).fold(f32::MAX, f32::min)), [0, 1, 2].map(|k| of(k).fold(f32::MIN, f32::max)));
    m.bounds = [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]];
    m
}

/// A renderer with the rooms `rooms` (their names) in memory.
fn renderer(rooms: &[(&str, &[Square])]) -> Renderer {
    let gpu = Gpu::headless().unwrap_or_else(|e| panic!("NO GRAPHICS CARD: {e}"));
    let mut r = Renderer::new(gpu, None);
    for (name, texel) in [("red", [255, 0, 0]), ("blue", [0, 0, 255]), ("grey", [96, 96, 96])] {
        let texels = vec![texel[0], texel[1], texel[2], engine::draw2d::Texel::SOLID];
        r.add_picture(&format!("pictures3d/{name}"), &Picture { width: 1, height: 1, layers: 1, texels });
    }
    for (name, squares) in rooms {
        r.add_mesh(&format!("meshes/{name}"), &mesh(squares));
    }
    r
}

/// The camera at `eye`, turned `turn` about the upright and looking down by `down` (radians; the world's up is -y).
fn camera(eye: [f32; 3], turn: f32, down: f32) -> Camera {
    let ((s, c), (t, d)) = (turn.sin_cos(), down.sin_cos());
    let (right, below, ahead) = ([c, 0.0, -s], [-s * t, d, -c * t], [s * d, t, c * d]);
    Camera { world: Transform { rotation: std::array::from_fn(|k| [right[k], below[k], ahead[k]]), translation: eye }, distance: 224.0, screen: [320.0, 224.0], cut: false }
}

fn frame(room: &str, at: [f32; 3], camera: Camera) -> Frame {
    let mut f = Frame { camera, screen_effects: true, ..Frame::default() };
    f.rooms.push(Room { id: Id(1), mesh: MeshName::new(&format!("meshes/{room}")), world: Transform { translation: at, ..Transform::IDENTITY }, groups: vec![0] });
    f
}

fn draw(r: &mut Renderer, f: &Frame, name: &str) -> Vec<[u8; 4]> {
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
    bytes.as_chunks::<4>().0.to_vec()
}

const WALL: Square = Square { x: 0.0, y: 0.0, z: 0.0, half: 4.0, picture: "grey", behind: 99 };
/// 26 of the game's units behind its wall, as the dark hospital's door.
const DEEP: f32 = 26.0 / 256.0;

/// How many pixels of `a` are red.
fn red(a: &[[u8; 4]]) -> usize {
    a.iter().filter(|p| p[0] > 100 && p[2] < 50).count()
}

/// A laid face takes the light of the place it is seen at, its wall's: a grey sheet laid on a grey wall under a lamp is
/// not to be told from the wall, however the camera looks down at it and however far from the world's middle it stands.
/// (Its place on the wall once found by undoing the view's rows, which carry the picture's aspect in their heights: tens
/// of centimetres off as the camera looked down.)
#[test]
fn a_laid_face_is_lit_where_it_is_seen() {
    let mut r = renderer(&[("bare", &[WALL]), ("laid", &[WALL, Square { z: DEEP, half: 0.6, behind: 2, ..WALL }])]);
    let mut looks = engine::looks::Looks::default();
    looks.general.set("lighting", "on").unwrap();
    r.set_looks(looks);
    let at = [113.0, 0.0, 40.0];
    for (n, (away, down)) in [(2.0, 0.0), (2.0, 0.35), (1.2, 0.5), (3.0, -0.3)].into_iter().enumerate() {
        let eye = [at[0], away * -f32::tan(down), at[2] - away];
        let light = Light { id: Id(1), kind: LightKind::Point, place: [at[0] + 0.3, -0.2, at[2] - 1.5], direction: [0.0, 0.0, 1.0], colour: [1.0; 3], strength: 0.25, source: "", carried: None };
        let [bare, laid] = ["bare", "laid"].map(|room| {
            let mut f = frame(room, at, camera(eye, 0.0, down));
            f.lights = vec![light.clone()];
            f.environment = Environment { ambient: 0.1, tint: [1.0; 3], brightest: 2.0, fog: Fog::default(), brightness: 0.0 };
            draw(&mut r, &f, &format!("lit-{room}-{n}"))
        });
        let (least, most) = bare.iter().fold((255, 0), |(l, m), p| (l.min(p[0]), m.max(p[0])));
        assert!(most > least + 40, "the wall is lit in a pool: {least} to {most}");
        let off = bare.iter().zip(&laid).map(|(a, b)| a[0].abs_diff(b[0])).max().unwrap();
        // (A pixel here and there rounds the other way: 1 of 255, once 2.)
        assert!(off <= 2, "looking down by {down} from {away} m: the sheet's light is {off} of 255 off its wall's");
    }
}

/// A laid face stays whole over its wall when one of its corners passes behind the camera (a door seen along a corridor's
/// wall): as many of its pixels are seen with the wall as with none.
#[test]
fn a_laid_face_reaching_behind_the_camera_is_drawn_whole_over_its_wall() {
    let door = || Square { z: DEEP, half: 1.0, picture: "red", behind: 2, ..WALL };
    let mut r = renderer(&[("alone", &[door()]), ("laid", &[WALL, door()])]);
    let mut seen = 0;
    for n in 0..60 {
        let (away, along) = (0.25 + 0.05 * (n % 5) as f32, -0.9 + 0.15 * (n / 5) as f32);
        for turn in [0.9f32, 1.2, 1.5] {
            // (Its near edge, a metre to the other side, lies behind the camera.)
            let c = camera([along, 0.1, -away], turn, 0.2);
            let [alone, laid] = ["alone", "laid"].map(|room| red(&draw(&mut r, &frame(room, [0.0; 3], c), &format!("near-{room}"))));
            assert_eq!(laid, alone, "{away} m from the wall, {along} m along it, turned {turn}");
            seen += usize::from(alone > 0);
        }
    }
    assert!(seen > 100, "the door is in the pictures: {seen}");
}

/// With the console's whole-pixel corners (Resolution Original, Steady 3D Off) a laid face keeps its wall's depth as its
/// corners move to their pixels.
#[test]
fn a_laid_face_with_its_corners_snapped_stays_over_its_wall() {
    use engine::picture::Steady;
    use gpu::picture::{Picture, Resolution, Scale};
    let sheet = || Square { z: DEEP, half: 0.4, picture: "red", behind: 2, ..WALL };
    let mut r = renderer(&[("alone", &[sheet()]), ("laid", &[WALL, sheet()])]);
    r.set_picture(Picture { resolution: Resolution::Times(1), scale: Scale::FillHard, steady: Steady::Off, ..Picture::PLAIN });
    let mut seen = 0;
    for n in 0..240 {
        let (turn, away) = (0.6 + 0.011 * (n % 80) as f32, 0.5 + 0.7 * (n / 80) as f32);
        let c = camera([-away * turn.tan(), 0.07 * (n % 7) as f32, -away], turn, 0.1 * (n % 5) as f32);
        let [alone, laid] = ["alone", "laid"].map(|room| red(&draw(&mut r, &frame(room, [0.0; 3], c), &format!("snapped-{room}"))));
        assert_eq!(laid, alone, "turned {turn}, {away} m from the wall");
        seen += usize::from(alone > 0);
    }
    assert!(seen > 200, "the sheet is in the pictures: {seen}");
}

/// So does an effect lying on a mark drawn nearer than it lies (renderer.rs `effect_on`): with its corners snapped or
/// not, as many of its pixels are seen over the wall and the slanted mark on it as with nothing behind it.
#[test]
fn an_effect_on_a_mark_with_its_corners_snapped_stays_over_it() {
    use engine::picture::Steady;
    use engine::scene::{Item, PictureName, Shape};
    use gpu::picture::{Picture, Resolution, Scale};
    let mut r = renderer(&[]);
    let mut m = mesh(&[WALL, Square { half: 0.4, picture: "blue", behind: 0, ..WALL }]);
    (m.materials[1].blend, m.materials[1].see_through) = (Blend::Add, true);
    // (Its left corners a unit and a half under the wall, its right ones as far over it.)
    for (corner, z) in [(4, 1.5), (5, -1.5), (6, 1.5), (7, -1.5)] {
        m.positions[corner * 3 + 2] = z / 256.0;
    }
    r.add_mesh("meshes/marked", &m);
    let corners = [[0.0, -0.3, 0.0], [0.6, -0.3, 0.0], [0.0, 0.3, 0.0], [0.6, 0.3, 0.0]];
    let pool = Item { id: Id(9), shape: Shape::Decal { corners, places: [[0.0; 2]; 4] }, picture: PictureName::new("pictures3d/red"), colour: [1.0; 3], blend: Blend::Opaque, dither: false, mark: None, bands: None, lit: false, nearer: 0.0, ordered_at: None, ordered_nearer: None, layer: 0, cut: false, flame: false, light: None };
    for picture in [Picture::PLAIN, Picture { resolution: Resolution::Times(1), scale: Scale::FillHard, steady: Steady::Off, ..Picture::PLAIN }] {
        r.set_picture(picture);
        let mut seen = 0;
        for n in 0..240 {
            let (turn, away) = (0.4 + 0.012 * (n % 80) as f32, 0.7 + 0.8 * (n / 80) as f32);
            let c = camera([-away * turn.tan(), 0.07 * (n % 7) as f32, -away], turn, 0.1 * (n % 5) as f32);
            let [alone, over] = [false, true].map(|with| {
                let mut f = frame("marked", [0.0; 3], c);
                if !with {
                    f.rooms.clear();
                }
                f.items = vec![pool.clone()];
                red(&draw(&mut r, &f, "pool-snapped"))
            });
            assert_eq!(over, alone, "{:?}: turned {turn}, {away} m from the wall", picture.resolution);
            seen += usize::from(alone > 0);
        }
        assert!(seen > 200, "the pool is in the pictures: {seen}");
    }
}

/// The records of a wall in a corner (a floor a metre under the middle, a side wall 0.6 m beside it), named "wall", and of
/// `model`, both baked as the disc's conversion bakes them, the model standing at `at`; `on_wall`: more of the room's own
/// faces.
fn baked(name: &str, on_wall: &[Square], model: Mesh, at: Transform) -> PathBuf {
    use gpu::ground::{Baker, placement_file, room_file, write_placement, write_room};
    use std::time::Duration;
    let dir = std::env::temp_dir().join(format!("engine-gpu-laid-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // (Of four faces: what lies over their joins is shaded by each where it is.)
    let mut squares: Vec<Square> = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].map(|(x, y)| Square { x, y, half: 1.0, ..WALL }).into();
    squares.extend(on_wall.iter().map(|s| Square { ..*s }));
    let mut wall = mesh(&squares);
    // The side wall, facing -x, and the floor, facing up (-y), of the wall's own part.
    for (corners, normal) in [
        ([[0.6, -2.0, 0.0], [0.6, -2.0, -4.0], [0.6, 2.0, 0.0], [0.6, 2.0, -4.0]], [-1.0, 0.0, 0.0]),
        ([[-2.0, 1.0, 0.0], [2.0, 1.0, 0.0], [-2.0, 1.0, -4.0], [2.0, 1.0, -4.0]], [0.0, -1.0, 0.0]),
    ] {
        let c = wall.bones.len() as u32;
        for (k, p) in corners.iter().enumerate() {
            wall.positions.extend(p);
            wall.normals.extend(normal);
            wall.places.extend([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]][k]);
            wall.colours.extend([128, 128, 128, 255]);
            wall.bones.push(0);
        }
        wall.parts.push(MeshPart { material: 0, first: wall.indices.len() as u32, count: 6, group: 0, behind: 99 });
        wall.indices.extend([c, c + 1, c + 2, c + 2, c + 1, c + 3]);
    }
    wall.bounds = [-2.0, -2.0, -4.0, 2.0, 2.0, 0.0];
    engine::named::write_record(&dir, "wall", &mut wall).unwrap();
    engine::named::write_record(&dir, "thing", &mut model.clone()).unwrap();
    let mut grey = Picture { width: 1, height: 1, layers: 1, texels: vec![96, 96, 96, engine::draw2d::Texel::SOLID] };
    engine::named::write_record(&dir, "grey", &mut grey).unwrap();
    let mut baker = Baker::new(&dir).unwrap_or_else(|e| panic!("NO GRAPHICS CARD: {e}"));
    let room = baker.bake(("meshes/wall", Transform::IDENTITY), &[], 1.5, Duration::from_secs(30), &[]).expect("the wall baked");
    write_room(&room_file(&dir, "meshes/wall"), &room).unwrap();
    let placed = baker.bake_placement(("meshes/thing", at), &[("meshes/wall", Transform::IDENTITY)], 1.5, Duration::from_secs(30), &[]).expect("the model baked");
    write_placement(&placement_file(&dir, "meshes/thing", &at), "meshes/thing", &at, &placed).unwrap();
    dir
}

/// The wall of `baked`, and its model at `at` when given, drawn with the grounding shown alone, once all of it is in.
fn grounded(dir: &std::path::Path, shows: &[Option<Transform>], name: &str) -> Vec<Vec<[u8; 4]>> {
    let gpu = Gpu::headless().unwrap_or_else(|e| panic!("NO GRAPHICS CARD: {e}"));
    let mut r = Renderer::new(gpu, Some(dir));
    let mut looks = engine::looks::Looks::default();
    for (k, v) in [("grounding", "on"), ("grounding.show", "on")] {
        looks.general.set(k, v).unwrap();
    }
    r.set_looks(looks);
    let mut step = 0;
    shows
        .iter()
        .map(|at| {
            let mut last = Vec::new();
            for _ in 0..4 {
                step += 1;
                let mut f = frame("wall", [0.0; 3], camera([0.0, 0.0, -2.5], 0.0, 0.0));
                f.place = "test".into();
                f.clock.step = step;
                if let Some(world) = at {
                    f.models.push(engine::scene::Model { id: Id(2), mesh: MeshName::new("meshes/thing"), world: *world, look: engine::scene::Look::default(), cut: false });
                }
                last = draw(&mut r, &f, &format!("{name}-{step}"));
                assert!(r.wait_for_records(std::time::Duration::from_secs(20)));
            }
            last
        })
        .collect()
}

/// The wall's shade and the model's, a hundred and more pixels round the model's middle at (`x`, `y`) metres.
fn round(a: &[[u8; 4]], x: f32, y: f32) -> Vec<u8> {
    let (px, py) = (W as f32 / 2.0 + x * 0.7 * W as f32 / 2.5, H as f32 / 2.0 + y * 0.93 * H as f32 / 2.5);
    (-6..=6).flat_map(|dy: i32| (-6..=6).map(move |dx: i32| a[((py as i32 + dy) * W as i32 + px as i32 + dx) as usize][0])).collect()
}

/// An object's sheet lying a little behind a room's wall (the hospital's paper map) is drawn on the wall and shaded as
/// the wall is there: its own bake, made where it really stands, under the wall, is dark, and it came out black.
#[test]
fn an_objects_sheet_laid_on_a_wall_takes_the_walls_contact_shade() {
    // Two sheets four units behind the wall, side by side, the second nearer the corner, where the wall is darker.
    let sheets = mesh(&[Square { x: -0.2, half: 0.2, z: 4.0 / 256.0, behind: 2, ..WALL }, Square { x: 0.25, half: 0.2, z: 4.0 / 256.0, behind: 2, ..WALL }]);
    let there = Transform { translation: [0.0, 0.1, 0.0], ..Transform::IDENTITY };
    let dir = baked("map", &[], sheets, there);
    let pictures = grounded(&dir, &[None, Some(there), None, Some(there)], "map");
    let [bare, on, off, back] = &pictures[..] else { unreachable!() };
    let mut shades = Vec::new();
    for x in [-0.2, 0.25] {
        let (wall, sheet) = (round(bare, x, 0.1), round(on, x, 0.1));
        let (least, most) = (*wall.iter().min().unwrap(), *wall.iter().max().unwrap());
        assert!(most > 60, "the wall is not dark there: {most}");
        assert!(sheet.iter().all(|&s| (i32::from(least) - 3..=i32::from(most) + 3).contains(&i32::from(s))), "the wall is {least} to {most} there, the sheet {:?}", (sheet.iter().min(), sheet.iter().max()));
        shades.push(sheet[sheet.len() / 2]);
    }
    assert!(shades[1] + 5 < shades[0], "each sheet the shade of its own place: {shades:?}");
    assert!(bare == off, "the sheets taken, the wall as before");
    assert!(on == back, "back where they hung, shaded as before");
    let _ = std::fs::remove_dir_all(&dir);
}

/// So is an object's face laid on another of its own (a notice a little behind its board's front).
#[test]
fn an_objects_face_laid_on_its_own_takes_that_ones_contact_shade() {
    let board = |notice: bool| {
        let front = Square { half: 0.4, z: -0.3, behind: 4, ..WALL };
        if notice { mesh(&[front, Square { half: 0.2, z: -0.3 + 4.0 / 256.0, behind: 2, ..WALL }]) } else { mesh(&[front]) }
    };
    let [bare, on] = [false, true].map(|notice| {
        let dir = baked(if notice { "notice" } else { "board" }, &[], board(notice), Transform::IDENTITY);
        let mut p = grounded(&dir, &[Some(Transform::IDENTITY)], "board");
        let _ = std::fs::remove_dir_all(&dir);
        p.remove(0)
    });
    let (board, notice) = (round(&bare, 0.0, 0.0), round(&on, 0.0, 0.0));
    let (least, most) = (*board.iter().min().unwrap(), *board.iter().max().unwrap());
    assert!(notice.iter().all(|&s| (i32::from(least) - 3..=i32::from(most) + 3).contains(&i32::from(s))), "the board is {least} to {most} there, the notice {:?}", (notice.iter().min(), notice.iter().max()));
}

/// A room's face laid on its wall (a picture reaching down to the floor) is shaded as the wall is everywhere on
/// it, darker toward its foot as the wall beside it is; and with something standing before it, which charts the wall (and
/// the picture, by itself: dark) again, as the wall is then.
#[test]
fn a_rooms_laid_face_is_shaded_as_its_wall_with_and_without_an_object_before_it() {
    // (A unit behind it: a deeper one is seen a little beside the place of the wall it covers.)
    let door = Square { x: 0.1, y: 0.6, half: 0.4, z: 1.0 / 256.0, behind: 2, ..WALL };
    // (A box's front and top 15 cm before the wall, on the floor.)
    let mut thing = mesh(&[Square { half: 0.2, y: -0.2, z: -0.2, behind: 0, ..WALL }]);
    for (k, p) in [[-0.2, -0.4, 0.2], [0.2, -0.4, 0.2], [-0.2, -0.4, -0.2], [0.2, -0.4, -0.2]].iter().enumerate() {
        thing.positions.extend(p);
        thing.normals.extend([0.0, -1.0, 0.0]);
        thing.places.extend([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]][k]);
        thing.colours.extend([128, 128, 128, 255]);
        thing.bones.push(0);
    }
    thing.indices.extend([4, 5, 6, 6, 5, 7]);
    thing.parts.push(MeshPart { material: 0, first: 6, count: 6, group: 0, behind: 0 });
    thing.bounds = [-0.2, -0.4, -0.2, 0.2, 0.0, 0.2];
    let at = Transform { translation: [0.45, 1.0, -0.35], ..Transform::IDENTITY };
    let [bare, laid] = [false, true].map(|with| {
        let dir = baked(if with { "door" } else { "no-door" }, if with { std::slice::from_ref(&door) } else { &[] }, thing.clone(), at);
        let p = grounded(&dir, &[None, Some(at), None], if with { "door" } else { "no-door" });
        let _ = std::fs::remove_dir_all(&dir);
        p
    });
    assert!(bare[0].iter().zip(&bare[1]).filter(|(a, b)| a[0] > b[0] + 5).count() > 200, "the object darkens the wall and the floor");
    for (n, (a, b)) in bare.iter().zip(&laid).enumerate() {
        // (Down to the foot itself, where the wall goes from grey to black within three pixels: row 205.)
        let off = a.iter().zip(b).take(205 * W as usize).map(|(a, b)| a[0].abs_diff(b[0])).max().unwrap();
        assert!(off <= 10, "picture {n}: the picture is {off} of 255 off the wall's shade there");
    }
}
