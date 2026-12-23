// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The renderer drawing small made-up scenes into an offscreen picture (never a window), read back and checked pixel
//! by pixel: depth decides what is in front whatever the order, the game's blends, bones, cut-out texels, shades, the
//! game's light and fog in its own values laid as Version 1's Full Color lays them, the camera's framing, effects,
//! records read from files once, and the 2D canvas on top.
//!
//! These tests need a graphics card. Without one each fails and says so: nothing passes unchecked.
//! With `ENGINE_GPU_PICTURES=<folder>` set, the pictures drawn are also saved there as PNG files to look at.

use std::path::PathBuf;
use std::time::Duration;

use engine::assets::{Material, Mesh, MeshPart, Picture};
use engine::draw2d::{self, Canvas, Draw, DrawKind, Rgb, Screen, Textures, Tint};
use engine::scene::{
    Blend, Camera, Character, Environment, Fog, Frame, Frames, Id, Item, ItemLight, ItemView, Light, LightKind, Look, Mark,
    MeshName, Model, Part, PictureName, Shape, Shown, Transform,
};
use gpu::{Gpu, Offscreen, Renderer, camera};

const SRGB: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const FLOAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

// ---- Helpers ----

fn renderer() -> Renderer {
    renderer_reading(None)
}

fn renderer_reading(records: Option<&std::path::Path>) -> Renderer {
    match Gpu::headless() {
        Ok(gpu) => Renderer::new(gpu, records),
        Err(e) => panic!(
            "NO GRAPHICS CARD: {e}. The renderer's tests draw on a graphics card and checked nothing here; run them on \
             a computer with one (any Mac with Metal)."
        ),
    }
}

/// The camera at the world's origin looking along +z (y down), the game's usual view: distance 224 of 224 lines.
fn camera() -> Camera {
    Camera { world: Transform::IDENTITY, distance: 224.0, screen: [320.0, 224.0], cut: false }
}

fn at(x: f32, y: f32, z: f32) -> Transform {
    Transform { translation: [x, y, z], ..Transform::IDENTITY }
}

/// A turn of `angle` radians about the up axis.
fn about_y(angle: f32) -> [[f32; 3]; 3] {
    let (s, c) = angle.sin_cos();
    [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]
}

/// A picture of `w` x `h` texels, each `texel` ([r, g, b, mark]).
fn picture(w: u32, h: u32, texels: &[[u8; 4]]) -> Picture {
    assert_eq!(texels.len() as u32, w * h);
    Picture { width: w, height: h, layers: 1, texels: texels.iter().flatten().copied().collect() }
}

fn solid(r: u8, g: u8, b: u8) -> Picture {
    picture(1, 1, &[[r, g, b, draw2d::Texel::SOLID]])
}

fn see_through(r: u8, g: u8, b: u8) -> Picture {
    picture(1, 1, &[[r, g, b, draw2d::Texel::SEE_THROUGH]])
}

fn material(picture: &str, blend: Blend, see_through: bool) -> Material {
    Material { picture: picture.into(), layer: 0, blend, see_through, dither: false, ordered_at: 0.0, flat: false }
}

/// One square of a mesh: its four corners (top left, top right, bottom left, bottom right), its material, its
/// corners' bones and the texel size its picture places span.
struct Square {
    corners: [[f32; 3]; 4],
    material: u32,
    bones: [u16; 4],
    texels: [f32; 2],
}

fn square(corners: [[f32; 3]; 4], material: u32) -> Square {
    Square { corners, material, bones: [0; 4], texels: [1.0, 1.0] }
}

/// A flat square facing the camera, `half` metres to each side of (x, y) at depth z.
fn facing(x: f32, y: f32, z: f32, half: f32) -> [[f32; 3]; 4] {
    [[x - half, y - half, z], [x + half, y - half, z], [x - half, y + half, z], [x + half, y + half, z]]
}

fn mesh(squares: &[Square], materials: Vec<Material>, shade: u8) -> Mesh {
    let mut m = Mesh { materials, ..Mesh::default() };
    for (i, s) in squares.iter().enumerate() {
        let base = (i * 4) as u32;
        for (k, c) in s.corners.iter().enumerate() {
            m.positions.extend_from_slice(c);
            m.normals.extend_from_slice(&[0.0, 0.0, -1.0]);
            let place = [[0.0, 0.0], [s.texels[0], 0.0], [0.0, s.texels[1]], [s.texels[0], s.texels[1]]][k];
            m.places.extend_from_slice(&place);
            m.colours.extend_from_slice(&[shade, shade, shade, 255]);
            m.bones.push(s.bones[k]);
        }
        m.indices.extend([0, 1, 2, 1, 3, 2].map(|k| base + k));
        m.parts.push(MeshPart { material: s.material, first: (i * 6) as u32, count: 6, group: 0, behind: 0 });
    }
    m
}

fn model(id: u64, mesh: &str, world: Transform) -> Model {
    Model { id: Id(id), mesh: MeshName::new(mesh), world, look: Look::default(), cut: false }
}

/// A step of the world: its view, `models`, and the world's screen effects (the sky, the Brightness Level's grey).
fn frame(models: Vec<Model>) -> Frame {
    Frame { camera: camera(), models, screen_effects: true, ..Frame::default() }
}

/// A picture drawn and read back.
struct Drawn {
    bytes: Vec<u8>,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
}

impl Drawn {
    /// The pixel at (x, y) as [r, g, b, a]: bytes for an sRGB picture, linear values for a floating-point one.
    fn at(&self, x: u32, y: u32) -> [f32; 4] {
        let i = (y * self.width + x) as usize;
        match self.format {
            FLOAT => std::array::from_fn(|k| {
                let o = i * 8 + k * 2;
                half_to_f32(u16::from_le_bytes([self.bytes[o], self.bytes[o + 1]]))
            }),
            _ => std::array::from_fn(|k| self.bytes[i * 4 + k] as f32),
        }
    }

    fn rgb(&self, x: u32, y: u32) -> [f32; 3] {
        let p = self.at(x, y);
        [p[0], p[1], p[2]]
    }

    /// Saved as a PNG when ENGINE_GPU_PICTURES names a folder.
    fn save(&self, name: &str) {
        let Some(dir) = std::env::var_os("ENGINE_GPU_PICTURES") else { return };
        let path = PathBuf::from(dir).join(format!("{name}.png"));
        let rgba: Vec<u8> = (0..self.height)
            .flat_map(|y| (0..self.width).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                let p = self.at(x, y);
                match self.format {
                    FLOAT => p.map(|v| (encode(v.clamp(0.0, 1.0)) * 255.0).round() as u8),
                    _ => p.map(|v| v as u8),
                }
            })
            .collect();
        let file = std::fs::File::create(&path).expect("picture file");
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().unwrap().write_image_data(&rgba).unwrap();
    }
}

fn draw(r: &mut Renderer, frame: &Frame, canvas: Option<&Canvas>, w: u32, h: u32, format: wgpu::TextureFormat) -> Drawn {
    let out = Offscreen::new(r.gpu(), w, h, format);
    r.draw(frame, canvas, &out.output());
    Drawn { bytes: out.read(r.gpu()), width: w, height: h, format }
}

fn half_to_f32(bits: u16) -> f32 {
    let sign = if bits >> 15 == 1 { -1.0 } else { 1.0 };
    let exp = ((bits >> 10) & 0x1f) as i32;
    let man = (bits & 0x3ff) as f32;
    sign * match exp {
        0 => man * 2f32.powi(-24),
        31 => f32::INFINITY,
        _ => (1.0 + man / 1024.0) * 2f32.powi(exp - 15),
    }
}

/// A value of the picture's (the game's whole values, 0 .. 248, its white: its 5-bit 31, eight to a step; held
/// there) as the screen shows it, a share of 255 (output.wgsl `shown`, Version 1's Full Color): the byte nearest the
/// line on which the console's step v (the value 8 v) is 8 v + v / 4, a half up (28 is 29).
fn shown(y: f32) -> f32 {
    let y = y.clamp(0.0, 248.0);
    let run = (y / 32.0).floor();
    let on_line = y + run + (y - run * 32.0 - 24.0).max(0.0) / 8.0;
    (on_line + 0.5).floor() / 255.0
}

/// One write of a value of the game's (0 .. 255) as Version 1 lays it in Full Color (scene.wgsl and output.wgsl
/// `laid`), in the picture's values: a shape the game dithers 4 lower (not under black, not over the game's white),
/// one it does not at the console's own value, its 5 bits.
fn laid(v: f32, dithered: bool) -> f32 {
    let v = v.floor();
    if dithered { (v - 4.0).clamp(0.0, 248.0) } else { (v.min(255.0) / 8.0).floor() * 8.0 }
}

/// A value of the picture's in light, as a floating-point output holds it.
fn in_light(y: f32) -> f32 {
    linear(shown(y))
}

/// A value on the screen's scale in linear light (as the final pass takes it, for a floating-point output).
fn linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn encode(l: f32) -> f32 {
    if l <= 0.0031308 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 }
}

/// Where the world point `p` lands on a 4:3 output `w` x `h` seen by `camera()`.
fn pixel_of(p: [f32; 3], w: u32, h: u32) -> (u32, u32) {
    let lens = camera::lens(&camera(), w as f32, h as f32).unwrap();
    let nx = lens.fx * p[0] / p[2];
    let ny = -lens.fy * p[1] / p[2];
    (((nx + 1.0) / 2.0 * w as f32) as u32, ((1.0 - ny) / 2.0 * h as f32) as u32)
}

fn close(a: [f32; 3], b: [f32; 3], within: f32) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= within)
}

const BLACK: [f32; 3] = [0.0, 0.0, 0.0];
const RED: [f32; 3] = [255.0, 0.0, 0.0];
const GREEN: [f32; 3] = [0.0, 255.0, 0.0];
const BLUE: [f32; 3] = [0.0, 0.0, 255.0];

/// A renderer with solid red, green, blue and white pictures.
fn with_colours() -> Renderer {
    let mut r = renderer();
    for (name, p) in [
        ("pictures3d/red", solid(255, 0, 0)),
        ("pictures3d/green", solid(0, 255, 0)),
        ("pictures3d/blue", solid(0, 0, 255)),
        ("pictures3d/white", solid(255, 255, 255)),
    ] {
        add_picture(&mut r, name, &p);
    }
    r
}

fn add_picture(r: &mut Renderer, name: &str, p: &Picture) {
    r.add_picture(name, p);
}

fn add_mesh(r: &mut Renderer, name: &str, m: &Mesh) {
    r.add_mesh(name, m);
}

/// A square mesh of one colour (`pictures3d/<colour>`), `half` metres to each side, at the model's origin.
fn coloured_square(r: &mut Renderer, colour: &str, half: f32) -> String {
    let name = format!("meshes/square-{colour}-{half}");
    let m = mesh(&[square(facing(0.0, 0.0, 0.0, half), 0)], vec![material(&format!("pictures3d/{colour}"), Blend::Opaque, false)], 128);
    add_mesh(r, &name, &m);
    name
}

// ---- Depth, not order ----

#[test]
fn the_depth_buffer_decides_what_is_in_front_whatever_the_order() {
    let mut r = with_colours();
    let near = coloured_square(&mut r, "red", 0.5);
    let far = coloured_square(&mut r, "green", 2.0);
    let a = frame(vec![model(1, &near, at(0.0, 0.0, 2.0)), model(2, &far, at(0.0, 0.0, 4.0))]);
    let b = frame(vec![model(2, &far, at(0.0, 0.0, 4.0)), model(1, &near, at(0.0, 0.0, 2.0))]);
    let (w, h) = (64, 48);
    for (n, f) in [("near-first", &a), ("far-first", &b)] {
        let d = draw(&mut r, f, None, w, h, SRGB);
        d.save(&format!("depth-{n}"));
        assert_eq!(d.rgb(32, 24), RED, "{n}: the near square in front");
        let (x, y) = pixel_of([1.5, 0.0, 4.0], w, h);
        assert_eq!(d.rgb(x, y), GREEN, "{n}: the far square beside it");
        assert_eq!(d.rgb(1, 1), BLACK, "{n}: nothing in the corner");
    }
    // Two squares 1 mm apart 30 m away never fight: the nearer one is whole.
    let near = coloured_square(&mut r, "blue", 40.0);
    let far = coloured_square(&mut r, "green", 40.0);
    for models in [
        vec![model(2, &far, at(0.0, 0.0, 30.001)), model(1, &near, at(0.0, 0.0, 30.0))],
        vec![model(1, &near, at(0.0, 0.0, 30.0)), model(2, &far, at(0.0, 0.0, 30.001))],
    ] {
        let d = draw(&mut r, &frame(models), None, w, h, SRGB);
        assert!((0..w).all(|x| (0..h).all(|y| d.rgb(x, y) == BLUE)), "1 mm at 30 m stays apart");
    }
}

/// A face the disc gives no material (no picture) shows nothing and hides nothing, a room's or a map model's: the wall
/// behind it is seen whole, as the game shows it (the floor the shop's katana was built on lies over the room's mats).
#[test]
fn a_face_with_no_material_shows_nothing_and_hides_nothing() {
    let mut r = with_colours();
    let (w, h) = (64, 48);
    let two = [square(facing(0.0, 0.0, 1.0, 40.0), 0), square(facing(0.0, 0.0, 0.0, 40.0), 1)];
    let m = mesh(&two, vec![material("pictures3d/red", Blend::Opaque, false), material("", Blend::Opaque, false)], 128);
    add_mesh(&mut r, "meshes/wall-and-bare", &m);
    let room = engine::scene::Room { id: Id(1), mesh: MeshName::new("meshes/wall-and-bare"), world: at(0.0, 0.0, 30.0), groups: vec![0] };
    for (what, f) in [("a room", Frame { rooms: vec![room], ..frame(Vec::new()) }), ("a model", frame(vec![model(2, "meshes/wall-and-bare", at(0.0, 0.0, 30.0))]))] {
        let d = draw(&mut r, &f, None, w, h, SRGB);
        assert!((0..w).all(|x| (0..h).all(|y| d.rgb(x, y) == RED)), "{what}: the wall behind the bare face");
    }
    // A solid thing with no material stays, white, in a room's one mesh with the faces that go: the levers of the
    // drawbridge's panel. (A box of 4 m before the wall, its six sides turned outwards.)
    let side = |a: usize, b: usize, c: usize, d: usize| {
        let at = |n: usize| [if n & 1 == 0 { -2.0 } else { 2.0 }, if n & 2 == 0 { -2.0 } else { 2.0 }, if n & 4 == 0 { -6.0 } else { -2.0 }];
        square([at(a), at(b), at(c), at(d)], 1)
    };
    let mut both = vec![square(facing(0.0, 0.0, 1.0, 40.0), 0), square(facing(0.0, 0.0, 0.0, 40.0), 1)];
    both.extend([side(0, 1, 2, 3), side(5, 4, 7, 6), side(4, 0, 6, 2), side(1, 5, 3, 7), side(4, 5, 0, 1), side(2, 3, 6, 7)]);
    let (bare, wall) = (material("", Blend::Opaque, false), material("pictures3d/red", Blend::Opaque, false));
    let mut m = mesh(&both, vec![wall, bare], 128);
    // (Its six sides one part, as the disc's faces of one material are.)
    m.parts.truncate(3);
    m.parts[2].count = 6 * 6;
    add_mesh(&mut r, "meshes/panel-and-lever", &m);
    let d = draw(&mut r, &frame(vec![model(3, "meshes/panel-and-lever", at(0.0, 0.0, 30.0))]), None, w, h, SRGB);
    assert!(d.rgb(w / 2, h / 2).iter().all(|&c| c > RED[0] * 0.5), "a solid thing with no material is seen: {:?}", d.rgb(w / 2, h / 2));
}

/// Faces of two things in one plane follow the game's drawing order (renderer.rs `InPlane`): of one layer, the thing
/// handed over first is seen, whichever is a tenth of a millimetre behind; of two layers, the nearer layer's (a mesh
/// part's `behind`), whichever is handed over first.
#[test]
fn faces_of_two_things_in_one_plane_follow_the_games_order() {
    let mut r = with_colours();
    let (w, h) = (64, 48);
    let square_behind = |r: &mut Renderer, colour: &str, behind: u8| {
        let name = format!("meshes/square-{colour}-behind-{behind}");
        let mut m = mesh(&[square(facing(0.0, 0.0, 0.0, 40.0), 0)], vec![material(&format!("pictures3d/{colour}"), Blend::Opaque, false)], 128);
        m.parts[0].behind = behind;
        add_mesh(r, &name, &m);
        name
    };
    let (blue, green) = (square_behind(&mut r, "blue", 2), square_behind(&mut r, "green", 2));
    for (blue_first, colour) in [(true, BLUE), (false, GREEN)] {
        for (blue_z, green_z) in [(30.0, 30.0001), (30.0001, 30.0)] {
            let (b, g) = (model(1, &blue, at(0.0, 0.0, blue_z)), model(2, &green, at(0.0, 0.0, green_z)));
            let models = if blue_first { vec![b, g] } else { vec![g, b] };
            let d = draw(&mut r, &frame(models), None, w, h, SRGB);
            assert!((0..w).all(|x| (0..h).all(|y| d.rgb(x, y) == colour)), "one layer: the one handed over first");
        }
    }
    let near_layer = square_behind(&mut r, "green", 0);
    for green_z in [30.0001, 29.9999] {
        let models = vec![model(1, &blue, at(0.0, 0.0, 30.0)), model(2, &near_layer, at(0.0, 0.0, green_z))];
        let d = draw(&mut r, &frame(models), None, w, h, SRGB);
        assert!((0..w).all(|x| (0..h).all(|y| d.rgb(x, y) == GREEN)), "two layers: the nearer layer's, handed over last");
    }
}

/// Across kinds of things the order is the hand-over's (`Frame::handed`): a room and a model in one plane, the one
/// handed over first is seen, whichever list it is in. A face turned the other way in that plane, handed over after it,
/// is never seen with it and does not move it nearer: a square half a millimetre nearer still stays in front of it.
/// And of a thing only its faces in the shared plane are moved.
#[test]
fn faces_in_one_plane_follow_the_hand_over_and_only_faces_turned_alike() {
    let mut r = with_colours();
    let (w, h) = (64, 48);
    let one = |r: &mut Renderer, name: &str, colour: &str, corners: [[f32; 3]; 4]| {
        add_mesh(r, name, &mesh(&[square(corners, 0)], vec![material(&format!("pictures3d/{colour}"), Blend::Opaque, false)], 128));
    };
    let c = facing(0.0, 0.0, 0.0, 40.0);
    one(&mut r, "meshes/blue-room", "blue", c);
    one(&mut r, "meshes/green-model", "green", c);
    let room = || engine::scene::Room { id: Id(9), mesh: MeshName::new("meshes/blue-room"), world: at(0.0, 0.0, 30.0), groups: vec![0] };
    for (room_first, colour) in [(true, BLUE), (false, GREEN)] {
        let mut f = Frame { camera: camera(), screen_effects: true, ..Frame::default() };
        let green = model(2, "meshes/green-model", at(0.0, 0.0, 30.0001));
        if room_first {
            f.hand_room(room());
            f.hand_model(green);
        } else {
            f.hand_model(green);
            f.hand_room(room());
        }
        let d = draw(&mut r, &f, None, w, h, SRGB);
        assert!((0..w).all(|x| (0..h).all(|y| d.rgb(x, y) == colour)), "the one handed over first (room first: {room_first})");
    }
    // Turned away: its corners the other way round.
    one(&mut r, "meshes/green-away", "green", [c[1], c[0], c[3], c[2]]);
    one(&mut r, "meshes/red-small", "red", facing(0.0, 0.0, 0.0, 2.0));
    let mut f = Frame { camera: camera(), screen_effects: true, ..Frame::default() };
    f.hand_model(model(1, "meshes/blue-room", at(0.0, 0.0, 30.0)));
    f.hand_model(model(2, "meshes/green-away", at(0.0, 0.0, 30.0)));
    f.hand_model(model(3, "meshes/red-small", at(0.0, 0.0, 29.9995)));
    let d = draw(&mut r, &f, None, w, h, SRGB);
    assert_eq!(d.rgb(w / 2, h / 2), RED, "the square half a millimetre nearer stays in front");
    assert_eq!(d.rgb(1, 1), BLUE, "the face turned away is not seen");
    // Only the faces in the shared plane move: a blue thing lying in the green one's plane, handed over before it,
    // is drawn over it there, while its own small square 10 cm nearer stays where it is: a red square half a
    // millimetre nearer than that is in front of it.
    add_mesh(&mut r, "meshes/blue-two", &mesh(&[square(c, 0), square(facing(0.0, 0.0, -0.1, 2.0), 0)], vec![material("pictures3d/blue", Blend::Opaque, false)], 128));
    let mut f = Frame { camera: camera(), screen_effects: true, ..Frame::default() };
    f.hand_model(model(1, "meshes/blue-two", at(0.0, 0.0, 30.0)));
    f.hand_model(model(2, "meshes/green-model", at(0.0, 0.0, 30.0)));
    f.hand_model(model(3, "meshes/red-small", at(0.0, 0.0, 29.8995)));
    let d = draw(&mut r, &f, None, w, h, SRGB);
    assert_eq!(d.rgb(1, 1), BLUE, "the faces in the shared plane: the one handed over first");
    assert_eq!(d.rgb(w / 2, h / 2), RED, "its faces in another plane are not moved");
}

/// Two rooms meeting at a join, each lying over the other there (the Twinfeeler's pit, map4_s03's SPU0203 and SPU0303):
/// each has sand (a farther layer) with a grating on it (a nearer layer), and each one's grating reaches over the
/// other's sand. The game draws every face at its own place in the order, the farther layer first, so both gratings
/// are seen whole. One move for each room's whole floor could give only one of the two: the other room's sand rose to
/// its grating's depth and fought it, a strip flipping every picture (docs/notes/worm-floor-seam.md).
#[test]
fn two_rooms_each_lying_over_the_other_at_a_join_show_both_gratings_whole() {
    let mut r = with_colours();
    let (w, h) = (64, 48);
    const WHITE: [f32; 3] = [255.0, 255.0, 255.0];
    let z = 30.0;
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32| [[x0, y0, z], [x1, y0, z], [x0, y1, z], [x1, y1, z]];
    // Each room: its sand (layer 5's place, 99 steps back) with a patch of sand lying on it (a stack's step over it, as
    // the pit's sand pieces lie on one another), and its grating (layer 0's, 2) a stack's step over the sand under it,
    // as the converter gives them.
    let room_mesh = |r: &mut Renderer, name: &str, sand: [[f32; 3]; 4], patch: [[f32; 3]; 4], grating: [[f32; 3]; 4], colours: [&str; 2]| {
        let mats = colours.iter().map(|c| material(&format!("pictures3d/{c}"), Blend::Opaque, false)).collect();
        let mut m = mesh(&[square(sand, 0), square(patch, 0), square(grating, 1)], mats, 128);
        m.parts[0].behind = 99;
        m.parts[1].behind = 99;
        m.parts[2].behind = 2;
        m.stacks = vec![0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1];
        add_mesh(r, name, &m);
    };
    // Room A left of the join (x 0), its sand reaching half a metre past it, its grating (blue) over B's sand above;
    // room B right of it, its sand half a metre past the join the other way, its grating (white) over A's sand below.
    let (a_patch, b_patch) = (rect(-14.0, -14.0, -10.0, -10.0), rect(10.0, 10.0, 14.0, 14.0));
    room_mesh(&mut r, "meshes/join-a", rect(-40.0, -40.0, 0.5, 40.0), a_patch, rect(-2.0, 0.0, 6.0, 6.0), ["green", "blue"]);
    room_mesh(&mut r, "meshes/join-b", rect(-0.5, -40.0, 40.0, 40.0), b_patch, rect(-6.0, -6.0, 2.0, 0.0), ["red", "white"]);
    let pixel = |p: [f32; 3]| pixel_of(p, w, h);
    for a_first in [true, false] {
        let mut f = Frame { camera: camera(), screen_effects: true, ..Frame::default() };
        let a = engine::scene::Room { id: Id(1), mesh: MeshName::new("meshes/join-a"), world: Transform::IDENTITY, groups: vec![0] };
        let b = engine::scene::Room { id: Id(2), mesh: MeshName::new("meshes/join-b"), world: Transform::IDENTITY, groups: vec![0] };
        if a_first {
            f.hand_room(a);
            f.hand_room(b);
        } else {
            f.hand_room(b);
            f.hand_room(a);
        }
        let d = draw(&mut r, &f, None, w, h, SRGB);
        d.save(&format!("join-a-first-{a_first}"));
        let wrong = |x0: f32, y0: f32, x1: f32, y1: f32, colour: [f32; 3]| {
            let (p, q) = (pixel([x0, y0, z]), pixel([x1, y1, z]));
            (p.0.min(q.0)..=p.0.max(q.0)).flat_map(|x| (p.1.min(q.1)..=p.1.max(q.1)).map(move |y| (x, y))).filter(|&(x, y)| d.rgb(x, y) != colour).count()
        };
        assert_eq!(wrong(1.5, 1.0, 5.0, 5.0, BLUE), 0, "A's grating over B's sand is whole (A handed over first: {a_first})");
        assert_eq!(wrong(-5.0, -5.0, -1.5, -1.0, WHITE), 0, "B's grating over A's sand is whole (A handed over first: {a_first})");
        assert_eq!(wrong(-14.0, 2.0, -10.0, 8.0, GREEN), 0, "A's sand");
        assert_eq!(wrong(10.0, -8.0, 14.0, -2.0, RED), 0, "B's sand");
    }
}

/// A face reaching behind the camera is drawn whole up to the camera, as Version 1 draws it: a floor running from 3 m
/// behind the camera to 100 m ahead fills the screen below the horizon (the bottom row sees it 2 m ahead), as a floor
/// that starts in front of the camera does; and so does a thing drawn nearer in depth (a blood drop's bias), and one
/// drawn over all. (Each corner behind the camera once kept its own depth term, and the card cut the face where that
/// crossed 0, next to its far corner: the floor was a sliver at the horizon.)
#[test]
fn a_face_reaching_behind_the_camera_is_drawn_whole() {
    let mut r = with_colours();
    let floor = |from: f32| [[-100.0, 1.0, 100.0], [100.0, 1.0, 100.0], [-100.0, 1.0, from], [100.0, 1.0, from]];
    let (w, h) = (64, 48);
    for from in [1.0, -0.01, -3.0] {
        let name = format!("meshes/floor-{from}");
        add_mesh(&mut r, &name, &mesh(&[square(floor(from), 0)], vec![material("pictures3d/red", Blend::Opaque, false)], 128));
        let d = draw(&mut r, &frame(vec![model(1, &name, Transform::IDENTITY)]), None, w, h, SRGB);
        d.save(&format!("floor-from-{from}"));
        for x in [0, w / 2, w - 1] {
            assert_eq!(d.rgb(x, h - 1), RED, "a floor from {from} m: the bottom row at x {x}");
            assert_eq!(d.rgb(x, h / 2 + 2), RED, "a floor from {from} m: just below the horizon at x {x}");
        }
        assert_eq!(d.rgb(w / 2, h / 2 - 2), BLACK, "a floor from {from} m: nothing above the horizon");
    }
    let places = [[0.0; 2]; 4];
    let colours = [[128, 0, 0]; 4];
    for nearer in [0.001, 0.125, 1e6] {
        let mut f = frame(vec![]);
        f.items = vec![Item { nearer, ..plain_item(Shape::Shaded { corners: floor(-3.0), places, colours }) }];
        let d = draw(&mut r, &f, None, w, h, SRGB);
        d.save(&format!("floor-nearer-{nearer}"));
        for x in [0, w / 2, w - 1] {
            assert!(d.rgb(x, h - 1)[0] > 80.0, "a floor drawn {nearer} m nearer: the bottom row at x {x}: {:?}", d.rgb(x, h - 1));
        }
    }
}

#[test]
fn a_cube_shows_its_near_faces() {
    let mut r = with_colours();
    add_picture(&mut r, "pictures3d/yellow", &solid(255, 255, 0));
    let h = 0.5;
    let p = |x: f32, y: f32, z: f32| [x * h, y * h, z * h];
    // Front (z-), back (z+), left (x-), right (x+), top (y-), bottom (y+).
    let faces = [
        [p(-1., -1., -1.), p(1., -1., -1.), p(-1., 1., -1.), p(1., 1., -1.)],
        [p(1., -1., 1.), p(-1., -1., 1.), p(1., 1., 1.), p(-1., 1., 1.)],
        [p(-1., -1., 1.), p(-1., -1., -1.), p(-1., 1., 1.), p(-1., 1., -1.)],
        [p(1., -1., -1.), p(1., -1., 1.), p(1., 1., -1.), p(1., 1., 1.)],
        [p(-1., -1., 1.), p(1., -1., 1.), p(-1., -1., -1.), p(1., -1., -1.)],
        [p(-1., 1., -1.), p(1., 1., -1.), p(-1., 1., 1.), p(1., 1., 1.)],
    ];
    let colours = ["red", "white", "green", "blue", "yellow", "white"];
    let squares: Vec<Square> = faces.iter().enumerate().map(|(i, f)| square(*f, i as u32)).collect();
    let materials = colours.iter().map(|c| material(&format!("pictures3d/{c}"), Blend::Opaque, false)).collect();
    add_mesh(&mut r, "meshes/cube", &mesh(&squares, materials, 128));
    let (w, hh) = (64, 48);
    let d = draw(&mut r, &frame(vec![model(1, "meshes/cube", at(0.0, 0.0, 3.0))]), None, w, hh, SRGB);
    d.save("cube-front");
    assert_eq!(d.rgb(32, 24), RED, "the front face");
    // Turned 45 degrees about the up axis: the front face on one side of the middle, a side face on the other.
    let turned = Transform { rotation: about_y(std::f32::consts::FRAC_PI_4), translation: [0.0, 0.0, 3.0] };
    let d = draw(&mut r, &frame(vec![model(1, "meshes/cube", turned)]), None, w, hh, SRGB);
    d.save("cube-turned");
    let (left, right) = (d.rgb(28, 24), d.rgb(36, 24));
    assert!(left != right && [RED, GREEN, BLUE].contains(&left) && [RED, GREEN, BLUE].contains(&right), "{left:?} {right:?}");
    assert!(!(0..w).any(|x| d.rgb(x, 24) == [255.0; 3]), "the back face is hidden");
    // Seen from above (the camera raised and looking down: its ahead, the third column, is the world's down), the top
    // face shows.
    let down = Camera {
        world: Transform { rotation: [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]], translation: [0.0, -3.0, 0.0] },
        ..camera()
    };
    let f = Frame { camera: down, models: vec![model(1, "meshes/cube", at(0.0, 0.0, 0.0))], ..Frame::default() };
    let d = draw(&mut r, &f, None, w, hh, SRGB);
    assert_eq!(d.rgb(32, 24), [255.0, 255.0, 0.0], "the top face from above");
}

/// One quad of `colour` as the converter writes the game's quads: its four corners (world places) and its two halves,
/// 0-1-2 then 2-1-3.
fn quad_mesh(r: &mut Renderer, name: &str, colour: &str, corners: [[f32; 3]; 4]) -> String {
    let mut m = Mesh { materials: vec![material(&format!("pictures3d/{colour}"), Blend::Opaque, false)], ..Mesh::default() };
    for c in corners {
        m.positions.extend_from_slice(&c);
        m.normals.extend_from_slice(&[0.0, 0.0, -1.0]);
        m.places.extend_from_slice(&[0.0, 0.0]);
        m.colours.extend_from_slice(&[128, 128, 128, 255]);
        m.bones.push(0);
    }
    m.indices.extend([0, 1, 2, 2, 1, 3]);
    m.parts.push(MeshPart { material: 0, first: 0, count: 6, group: 0, behind: 0 });
    let name = format!("meshes/{name}");
    add_mesh(r, &name, &m);
    name
}

#[test]
fn a_twisted_quad_is_kept_or_dropped_whole() {
    // A diamond 3 m ahead (corners left, top, bottom, right: both halves face the camera when flat), one corner pulled
    // towards the camera and across the middle, so that one half turns away while the other still faces. Version 1's
    // rule (gfx/mesh.rs `faces_camera`): the quad is drawn whole, its turned half too, when either half faces; it is
    // dropped only when neither does.
    let mut r = with_colours();
    let (w, h) = (256, 192);
    let (a, z) = (0.5, 3.0);
    let (left, top, bottom, right) = ([-a, 0.0, z], [0.0, -a, z], [0.0, a, z], [a, 0.0, z]);
    // The pulled corner 2 m ahead, seen at twice the diamond's half width on the other side.
    let across = |side: f32| [side * 2.0 * a * 2.0 / z, 0.0, 2.0];
    let only_turned = |side: f32| pixel_of([side * 1.5 * a / z, 0.0, 1.0], w, h);
    let facing_half = |side: f32| pixel_of([side * 0.5 * a / z, 0.0, 1.0], w, h);

    // The second half (2-1-3) turned away: its corner 3 pulled across to the left.
    let second = quad_mesh(&mut r, "twisted-second", "red", [left, top, bottom, across(-1.0)]);
    let d = draw(&mut r, &frame(vec![model(1, &second, at(0.0, 0.0, 0.0))]), None, w, h, SRGB);
    d.save("twisted-second-half-away");
    let (x, y) = only_turned(-1.0);
    assert_eq!(d.rgb(x, y), RED, "the turned-away second half is drawn with the first (at {x}, {y})");
    let (x, y) = facing_half(-1.0);
    assert_eq!(d.rgb(x, y), RED, "the facing first half");

    // The first half (0-1-2) turned away: its corner 0 pulled across to the right; the second half decides.
    let first = quad_mesh(&mut r, "twisted-first", "green", [across(1.0), top, bottom, right]);
    let d = draw(&mut r, &frame(vec![model(1, &first, at(0.0, 0.0, 0.0))]), None, w, h, SRGB);
    d.save("twisted-first-half-away");
    let (x, y) = only_turned(1.0);
    assert_eq!(d.rgb(x, y), GREEN, "the turned-away first half is drawn with the second (at {x}, {y})");
    let (x, y) = facing_half(1.0);
    assert_eq!(d.rgb(x, y), GREEN, "the facing second half");

    // Both halves turned away (the diamond seen from behind, its last corner pulled a little towards the camera):
    // nothing of it is drawn.
    let pulled = [a * 2.5 / z, 0.0, 2.5];
    let away = quad_mesh(&mut r, "twisted-away", "blue", [left, bottom, top, pulled]);
    let d = draw(&mut r, &frame(vec![model(1, &away, at(0.0, 0.0, 0.0))]), None, w, h, SRGB);
    d.save("twisted-both-halves-away");
    assert!((0..w).all(|x| (0..h).all(|y| d.rgb(x, y) == BLACK)), "a quad with both halves turned away is dropped whole");
}

/// A quad folded flat on itself: its fourth corner on the first one's side of the edge its halves share, so the second
/// half (2-1-3) lies on the first (0-1-2) in one plane at one depth. The game hands it over as one quad and its second
/// half is drawn after its first, so the second is seen wherever they lie on each other: from either side, turned any
/// way, near and far, by the depth's rounding or against it. And a face the game draws after the quad (a stack's step
/// over it) still covers both halves.
#[test]
fn a_quad_folded_flat_on_itself_shows_its_second_half() {
    let mut r = with_colours();
    // Red where the first half is, green where the second is, their edge between them.
    add_picture(&mut r, "pictures3d/red-green", &picture(2, 1, &[[255, 0, 0, 255], [0, 255, 0, 255]]));
    let corners = [[-0.8, 0.0, 0.0], [0.0, -0.5, 0.0], [0.0, 0.5, 0.0], [-0.5, 0.0, 0.0f32]];
    let mut m = Mesh { materials: vec![material("pictures3d/red-green", Blend::Opaque, false), material("pictures3d/blue", Blend::Opaque, false)], ..Mesh::default() };
    let mut quad = |corners: [[f32; 3]; 4], across: [f32; 4], stack: u8, material: u32| {
        let first = m.positions.len() as u32 / 3;
        for (c, u) in corners.iter().zip(across) {
            m.positions.extend_from_slice(c);
            m.normals.extend_from_slice(&[0.0, 0.0, -1.0]);
            m.places.extend_from_slice(&[u, 0.5]);
            m.colours.extend_from_slice(&[128, 128, 128, 255]);
            m.bones.push(0);
            m.stacks.push(stack);
        }
        m.parts.push(MeshPart { material, first: m.indices.len() as u32, count: 6, group: 0, behind: 0 });
        m.indices.extend([0, 1, 2, 2, 1, 3].map(|k| first + k));
    };
    quad(corners, [0.0, 1.0, 1.0, 2.0], 0, 0);
    add_mesh(&mut r, "meshes/folded", &m.clone());
    // The same with a face lying over its far end, both ways round (each is seen from its own side only).
    let mut quad = |corners: [[f32; 3]; 4]| {
        let first = m.positions.len() as u32 / 3;
        for c in corners {
            m.positions.extend_from_slice(&c);
            m.normals.extend_from_slice(&[0.0, 0.0, -1.0]);
            m.places.extend_from_slice(&[0.0, 0.5]);
            m.colours.extend_from_slice(&[128, 128, 128, 255]);
            m.bones.push(0);
            m.stacks.push(1);
        }
        m.parts.push(MeshPart { material: 1, first: m.indices.len() as u32, count: 6, group: 0, behind: 0 });
        m.indices.extend([0, 1, 2, 2, 1, 3].map(|k| first + k));
    };
    let over = [[-0.55, -0.3, 0.0], [-0.2, -0.3, 0.0], [-0.55, 0.3, 0.0], [-0.2, 0.3, 0.0f32]];
    quad(over);
    quad([over[1], over[0], over[3], over[2]]);
    add_mesh(&mut r, "meshes/folded-covered", &m);

    let (w, h) = (256, 192);
    let mut looked = 0;
    for (n, (turn, far)) in [(0.0, 2.0), (0.5, 3.0), (-1.1, 5.0), (3.4, 4.0), (2.6, 9.0), (0.9, 17.0), (4.1, 23.0)].into_iter().enumerate() {
        let world = Transform { rotation: about_y(turn), ..at(0.3, 0.1 * n as f32 - 0.2, far) };
        let seen = |p: [f32; 3]| pixel_of(std::array::from_fn(|i| world.rotation[i][0] * p[0] + world.rotation[i][1] * p[1] + world.rotation[i][2] * p[2] + world.translation[i]), w, h);
        let folded = draw(&mut r, &frame(vec![model(1, "meshes/folded", world)]), None, w, h, SRGB);
        let covered = draw(&mut r, &frame(vec![model(1, "meshes/folded-covered", world)]), None, w, h, SRGB);
        for i in 1..20 {
            for j in 1..20 {
                // Places inside the second half, its edges left out by a pixel at this distance.
                let (a, b) = (i as f32 / 20.0, j as f32 / 20.0);
                let p = [-0.5 * a, (1.0 - a) * (b - 0.5), 0.0];
                if a.min((1.0 - a) * b.min(1.0 - b)) < 0.012 * far {
                    continue;
                }
                let (x, y) = seen(p);
                assert_eq!(folded.rgb(x, y), GREEN, "turned {turn}, {far} m: the second half at ({x}, {y})");
                looked += 1;
                if p[0] < -0.2 - 0.012 * far && p[1].abs() < 0.3 - 0.012 * far {
                    assert_eq!(covered.rgb(x, y), BLUE, "turned {turn}, {far} m: the face over the quad at ({x}, {y})");
                }
            }
        }
    }
    assert!(looked > 300, "{looked} places looked at");
}

/// Where the rules for faces in one plane meet (docs/notes/coplanar-faces.md, "Where they meet"; the dark school's
/// washbasin is both): a face folded flat on itself with a mark over it. A mark folded as its surface is, in its plane, is
/// seen over both the surface's halves, its own second half over its first; a mark at a slant, which the marks' rule draws
/// over the surface, is seen whole where the surface's second half leans out the most, by its fourth corner.
#[test]
fn a_mark_over_a_folded_face_covers_both_its_halves() {
    let mut r = with_colours();
    add_picture(&mut r, "pictures3d/red-green", &picture(2, 1, &[[255, 0, 0, 255], [0, 255, 0, 255]]));
    let folded = [[-0.8, 0.0, 0.0], [0.0, -0.5, 0.0], [0.0, 0.5, 0.0], [-0.5, 0.0, 0.0f32]];
    // A square leaning on it round its fourth corner: one side half a millimetre before its plane, the other behind.
    let (off, half) = (0.0005, 0.08);
    let leaning = [[-0.5 - half, -half, -off], [-0.5 + half, -half, off], [-0.5 - half, half, -off], [-0.5 + half, half, off]];
    for (name, corners, across, colour, stack) in [("in-plane", folded, [0.0, 1.0, 1.0, 2.0], "red-green", 1), ("leaning", leaning, [0.0; 4], "blue", 0)] {
        let mut m = Mesh { materials: vec![material("pictures3d/white", Blend::Opaque, false), material(&format!("pictures3d/{colour}"), Blend::Opaque, true)], ..Mesh::default() };
        for (n, (corners, across, stack, behind)) in [(folded, [0.0; 4], 0, 4), (corners, across, stack, 0)].into_iter().enumerate() {
            let first = n as u32 * 4;
            for (c, u) in corners.iter().zip(across) {
                m.positions.extend_from_slice(c);
                m.normals.extend_from_slice(&[0.0, 0.0, -1.0]);
                m.places.extend_from_slice(&[u, 0.5]);
                m.colours.extend_from_slice(&[128, 128, 128, 255]);
                m.bones.push(0);
                m.stacks.push(stack);
            }
            m.indices.extend([0, 1, 2, 2, 1, 3].map(|k| first + k));
            m.parts.push(MeshPart { material: n as u32, first: n as u32 * 6, count: 6, group: 0, behind });
        }
        add_mesh(&mut r, &format!("meshes/{name}"), &m);
    }
    let (w, h) = (256, 192);
    let mut looked = [0, 0];
    for (n, (turn, far)) in [(0.0, 1.5), (0.5, 2.0), (-0.9, 3.0), (0.8, 5.0), (-0.4, 9.0), (3.4, 2.0), (2.6, 4.0)].into_iter().enumerate() {
        let world = Transform { rotation: about_y(turn), ..at(0.3, 0.1 * n as f32 - 0.2, far) };
        let seen = |p: [f32; 3]| pixel_of(std::array::from_fn(|i| world.rotation[i][0] * p[0] + world.rotation[i][1] * p[1] + world.rotation[i][2] * p[2] + world.translation[i]), w, h);
        let [in_plane, leaning] = ["in-plane", "leaning"].map(|name| draw(&mut r, &frame(vec![model(1, &format!("meshes/{name}"), world)]), None, w, h, SRGB));
        for i in 1..40 {
            for j in 1..40 {
                let p = [-0.8 * i as f32 / 40.0, j as f32 / 40.0 - 0.5, 0.0];
                // How far inside the first half, the second and the leaning square (its own sides), a pixel left out at each edge.
                let edge = 0.012 * far;
                let inside = |tip: f32| (0.5 * (1.0 - p[0] / tip) - p[1].abs()).min(-p[0]);
                let (first, second) = (inside(-0.8), inside(-0.5));
                let (x, y) = seen(p);
                if second > edge {
                    assert_eq!(in_plane.rgb(x, y), GREEN, "turned {turn}, {far} m: the mark's second half at ({x}, {y})");
                    looked[0] += 1;
                } else if first > edge && second < -edge {
                    assert_eq!(in_plane.rgb(x, y), RED, "turned {turn}, {far} m: the mark's first half at ({x}, {y})");
                    looked[0] += 1;
                }
                // (Seen from its own side alone.)
                if turn.abs() < 1.5 && (half - (p[0] + 0.5).abs()).min(half - p[1].abs()) > edge {
                    assert_eq!(leaning.rgb(x, y), BLUE, "turned {turn}, {far} m: the leaning mark at ({x}, {y})");
                    looked[1] += 1;
                }
            }
        }
    }
    assert!(looked[0] > 1000 && looked[1] > 40, "{looked:?} places looked at");
}

#[test]
fn a_triangle_kept_as_a_quad_faces_by_its_triangle_alone() {
    // The game keeps many triangles as quads with a corner repeated (the school toilet's wall by its door, Nov 21): the
    // quad's other half (2-1-3) has two corners at one place and no area. Version 1's test gives exactly no turn there,
    // so the quad is drawn when its triangle faces the camera and never otherwise; a determinant of floats gave the
    // empty half a rounding's sign, and a triangle turned away was drawn at some places and not at others. Here the
    // triangle turned away is laid at many places at once (its fourth corner on its third): nothing of it is drawn;
    // turned to the camera, it is.
    let mut r = with_colours();
    let (w, h) = (256, 192);
    let (a, z) = (0.5, 3.0);
    let (left, top, bottom) = ([-a, 0.0, z], [0.0, -a, z], [0.0, a, z]);
    let places: Vec<Transform> = (0..64)
        .map(|i| at((i % 8) as f32 * 0.37 - 1.3, (i / 8) as f32 * 0.29 - 1.0, (i % 5) as f32 * 0.61 - 1.1 + (i / 8) as f32 * 0.13))
        .collect();
    let away = quad_mesh(&mut r, "triangle-away", "blue", [left, bottom, top, top]);
    let models = places.iter().enumerate().map(|(i, &p)| model(i as u64 + 1, &away, p)).collect();
    let d = draw(&mut r, &frame(models), None, w, h, SRGB);
    d.save("triangle-as-quad-away");
    assert!((0..w).all(|x| (0..h).all(|y| d.rgb(x, y) == BLACK)), "a triangle turned away, kept as a quad, is never drawn");

    let facing = quad_mesh(&mut r, "triangle-facing", "red", [left, top, bottom, bottom]);
    let d = draw(&mut r, &frame(vec![model(1, &facing, at(0.0, 0.0, 0.0))]), None, w, h, SRGB);
    let (x, y) = pixel_of([-0.5 * a / z, 0.0, 1.0], w, h);
    assert_eq!(d.rgb(x, y), RED, "a triangle facing the camera, kept as a quad, is drawn");
}

// ---- Bones ----

#[test]
fn a_character_is_bent_by_its_bones_in_the_shader() {
    let mut r = with_colours();
    // Two squares: the left one's corners on bone 0, the right one's on bone 1.
    let left = Square { corners: facing(-0.25, 0.0, 0.0, 0.25), material: 0, bones: [0; 4], texels: [1.0, 1.0] };
    let right = Square { corners: facing(0.25, 0.0, 0.0, 0.25), material: 1, bones: [1; 4], texels: [1.0, 1.0] };
    let materials = vec![material("pictures3d/red", Blend::Opaque, false), material("pictures3d/green", Blend::Opaque, false)];
    add_mesh(&mut r, "meshes/two-bones", &mesh(&[left, right], materials, 128));
    let character = |bones: Vec<Transform>, mesh: &str, bone: u16| Character {
        id: Id(1),
        meshes: vec![Part { mesh: MeshName::new(mesh), bone }],
        bones,
        look: Look::default(),
        cut: false,
    };
    let (w, h) = (64, 48);
    // At rest: side by side.
    let rest = Frame { camera: camera(), characters: vec![character(vec![at(0.0, 0.0, 4.0), at(0.0, 0.0, 4.0)], "meshes/two-bones", 0)], ..Frame::default() };
    let d = draw(&mut r, &rest, None, w, h, SRGB);
    let (lx, ly) = pixel_of([-0.25, 0.0, 4.0], w, h);
    let (rx, ry) = pixel_of([0.25, 0.0, 4.0], w, h);
    assert_eq!((d.rgb(lx, ly), d.rgb(rx, ry)), (RED, GREEN));
    // Bone 1 moved 1 m right and turned a quarter about the up axis: the green square moves with it alone.
    let bent = Transform { rotation: about_y(0.3), translation: [1.0, 0.0, 4.0] };
    let f = Frame { camera: camera(), characters: vec![character(vec![at(0.0, 0.0, 4.0), bent], "meshes/two-bones", 0)], ..Frame::default() };
    let d = draw(&mut r, &f, None, w, h, SRGB);
    d.save("bones-bent");
    let moved = bent.apply([0.25, 0.0, 0.0]);
    let (mx, my) = pixel_of(moved, w, h);
    assert_eq!(d.rgb(lx, ly), RED, "bone 0's square stays");
    assert_eq!(d.rgb(rx, ry), BLACK, "bone 1's square has left its rest place");
    assert_eq!(d.rgb(mx, my), GREEN, "and is where bone 1 put it");
    // A mesh whose corners name no bones of their own takes its part's bone whole.
    let one = mesh(&[square(facing(0.0, 0.0, 0.0, 0.25), 0)], vec![material("pictures3d/blue", Blend::Opaque, false)], 128);
    add_mesh(&mut r, "meshes/on-a-bone", &one);
    let f = Frame { camera: camera(), characters: vec![character(vec![at(-9.0, 0.0, 4.0), at(1.0, 0.0, 4.0)], "meshes/on-a-bone", 1)], ..Frame::default() };
    let d = draw(&mut r, &f, None, w, h, SRGB);
    let (bx, by) = pixel_of([1.0, 0.0, 4.0], w, h);
    assert_eq!(d.rgb(bx, by), BLUE);
}

// ---- See-through texels and the game's blends ----

/// A model of one square (`half` metres to each side) whose see-through texels blend by the thing's own look.
fn glass(r: &mut Renderer, name: &str, pic: &str, half: f32) -> String {
    let name = format!("meshes/{name}");
    add_mesh(r, &name, &mesh(&[square(facing(0.0, 0.0, 0.0, half), 0)], vec![material(&format!("pictures3d/{pic}"), Blend::Opaque, true)], 128));
    name
}

/// A grey wall (the game's 128) at 5 m, and four see-through squares at 3 m, one per quarter of the picture, each with
/// one of the game's blends, on the values the screen shows (the game's white 1): a thing's own add (its look's), and a
/// shape's subtract, average and add a quarter (its material's). An averaged layer is laid 4 lower and a quarter-added
/// one 12, as Version 1's Full Color lays them (what the console's whole-number half and quarter lost on average).
#[test]
fn see_through_texels_blend_as_the_game_asks() {
    let mut r = renderer();
    add_picture(&mut r, "pictures3d/grey", &solid(128, 128, 128));
    add_picture(&mut r, "pictures3d/dim", &see_through(64, 64, 64));
    add_picture(&mut r, "pictures3d/bright", &see_through(255, 255, 255));
    add_mesh(&mut r, "meshes/wall", &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/grey", Blend::Opaque, false)], 128));
    let quarters = [(Blend::Add, "dim", -1.0, -1.0), (Blend::Subtract, "dim", 1.0, -1.0), (Blend::Average, "bright", -1.0, 1.0), (Blend::AddQuarter, "bright", 1.0, 1.0)];
    let mut models = vec![model(1, "meshes/wall", at(0.0, 0.0, 5.0))];
    for (i, (blend, pic, x, y)) in quarters.iter().enumerate() {
        let mut m = model(10 + i as u64, "", at(*x * 0.6, *y * 0.6, 3.0));
        if *blend == Blend::Add {
            m.mesh = MeshName::new(&glass(&mut r, "glass-add", pic, 0.5));
            m.look.blend = Blend::Add;
        } else {
            let name = format!("meshes/glass-{i}");
            add_mesh(&mut r, &name, &mesh(&[square(facing(0.0, 0.0, 0.0, 0.5), 0)], vec![material(&format!("pictures3d/{pic}"), *blend, true)], 128));
            m.mesh = MeshName::new(&name);
        }
        models.push(m);
    }
    // A see-through square behind the wall: hidden by the depth buffer.
    let hidden = glass(&mut r, "hidden", "bright", 9.0);
    let mut behind = model(99, &hidden, at(0.0, 0.0, 7.0));
    behind.look.blend = Blend::Add;
    models.push(behind);
    let (w, h) = (64, 48);
    let d = draw(&mut r, &frame(models), None, w, h, FLOAT);
    d.save("blends");
    // On the picture's whole values: the sum, the difference, half the sum less 4, a quarter of the new less 12.
    let (wall, dim) = (128.0f32, 64.0);
    let expect = [wall + dim, wall - dim, (248.0 - 4.0 + wall) / 2.0, wall + ((248.0f32 - 12.0) / 4.0).floor()].map(in_light);
    for (i, (blend, _, x, y)) in quarters.iter().enumerate() {
        let (px, py) = pixel_of([x * 0.6, y * 0.6, 3.0], w, h);
        let got = d.rgb(px, py);
        assert!(close(got, [expect[i]; 3], 0.004), "{blend:?}: {got:?}, expected {}", expect[i]);
    }
    let (px, py) = pixel_of([0.0, 0.0, 5.0], w, h);
    assert!(close(d.rgb(px, py), [in_light(wall); 3], 0.002), "the wall, untouched by what is behind it: {:?}", d.rgb(px, py));
    // The scene and the shown pass (nothing of the 2D drawn: the grade and the final pass as one): no blend pass.
    assert_eq!(r.stats().passes, 2, "the blends drawn in the scene's pass, far to near: {:?}", r.stats());
}

/// A blood pool's three passes (Subtract its shape, Subtract its colours, Add its shape back: the fog's colour taken
/// away and given back round the colours), each pass an item on the same corners as the game hands them over (`id`:
/// the first pass's), on a grey wall at 5 m, lying `behind` metres behind the wall's face.
fn pool_on_wall(id: u64, x: f32, behind: f32) -> Vec<Item> {
    let places = [[0.0; 2]; 4];
    let shape = Shape::Decal { corners: facing(x, 0.0, 5.0 + behind, 0.5), places };
    [Blend::Subtract, Blend::Subtract, Blend::Add]
        .into_iter()
        .enumerate()
        .map(|(k, blend)| Item { id: Id(id + k as u64), picture: PictureName::new("pictures3d/dim"), blend, ..plain_item(shape) })
        .collect()
}

/// The passes of one draw are one face in the game's order (renderer.rs `InPlane`): two pools lying in one plane
/// 4.5 mm behind a wall (a little more than the game's unit, so lying on no face) are two faces, stacked a step
/// apart, both still behind the wall: hidden whole. Each pass a face of its own, the six passes stood a millimetre
/// apart and the first pool's first Subtract came in front of the wall without its Add: darker than either.
#[test]
fn the_passes_of_one_draw_are_one_face() {
    let mut r = renderer();
    add_picture(&mut r, "pictures3d/grey", &solid(128, 128, 128));
    add_picture(&mut r, "pictures3d/dim", &see_through(64, 64, 64));
    add_mesh(&mut r, "meshes/wall", &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/grey", Blend::Opaque, false)], 128));
    let mut f = frame(vec![model(1, "meshes/wall", at(0.0, 0.0, 5.0))]);
    f.items = [pool_on_wall(10, 0.0, 0.0045), pool_on_wall(20, 0.0, 0.0045)].concat();
    let d = draw(&mut r, &f, None, 32, 24, FLOAT);
    assert!(close(d.rgb(16, 12), [in_light(128.0); 3], 0.002), "the wall, whole: {:?}", d.rgb(16, 12));
}

/// An effect lying within the game's unit (1/256 m) of a face lies on it (renderer.rs `lying_on`): a pool the game put
/// at the collision's height a unit behind the drawn wall (map2_s00's second alley) is drawn over the wall, whole: its
/// Add gives back what its first Subtract took, its colours' Subtract is seen (128 - 64). One farther than the game's
/// unit stays behind the wall, as the card's depth says.
#[test]
fn an_effect_within_the_games_unit_of_a_face_lies_on_it() {
    let mut r = renderer();
    add_picture(&mut r, "pictures3d/grey", &solid(128, 128, 128));
    add_picture(&mut r, "pictures3d/dim", &see_through(64, 64, 64));
    add_mesh(&mut r, "meshes/wall", &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/grey", Blend::Opaque, false)], 128));
    let mut f = frame(vec![model(1, "meshes/wall", at(0.0, 0.0, 5.0))]);
    f.items = [pool_on_wall(10, -1.0, 1.0 / 256.0), pool_on_wall(20, 1.0, 2.0 / 256.0)].concat();
    let (w, h) = (64, 48);
    let d = draw(&mut r, &f, None, w, h, FLOAT);
    let (x, y) = pixel_of([-1.0, 0.0, 5.0], w, h);
    assert!(close(d.rgb(x, y), [in_light(64.0); 3], 0.004), "the pool a unit behind, on the wall: {:?}", d.rgb(x, y));
    let (x, y) = pixel_of([1.0, 0.0, 5.0], w, h);
    assert!(close(d.rgb(x, y), [in_light(128.0); 3], 0.002), "the pool two units behind, hidden: {:?}", d.rgb(x, y));
}

/// The pool on a patch: `wall` (grey 200) with `on` lying on it, each face by its corners, its picture, its place in the
/// game's order and whether the game flags it see-through (a mark); every quad as the converter writes it.
fn wall_with(on: &[([[f32; 3]; 4], &str, u8, bool)]) -> Mesh {
    let mut m = Mesh::default();
    let wall = (facing(0.0, 0.0, 0.0, 9.0), "wall", 4, false);
    for (n, (corners, colour, behind, mark)) in std::iter::once(&wall).chain(on).enumerate() {
        m.materials.push(material(&format!("pictures3d/{colour}"), if *mark { Blend::Add } else { Blend::Opaque }, *mark));
        let first = n as u32 * 4;
        for c in corners {
            m.positions.extend_from_slice(c);
            m.normals.extend_from_slice(&[0.0, 0.0, -1.0]);
            m.places.extend_from_slice(&[0.5, 0.5]);
            m.colours.extend_from_slice(&[128, 128, 128, 255]);
            m.bones.push(0);
        }
        m.indices.extend([0, 1, 2, 2, 1, 3].map(|k| first + k));
        m.parts.push(MeshPart { material: n as u32, first: n as u32 * 6, count: 6, group: 0, behind: *behind });
    }
    m
}

/// An effect lying on a face drawn nearer than it lies is drawn over it (renderer.rs `effect_on`): a killed creature's
/// blood on the resort's patch of earth (RSRFFFD part 129), a mark a little under its ground at one end and over it at the
/// other, drawn nearer whole. Left in the ground's plane the pool was hidden under the patch. A pool half on the patch and
/// half on the open ground is seen whole, its three passes together (the ground less the colours' 64), from every side
/// and distance, on a room's patch and on a model's; so is one on a face laid flat under the surface (the school's floor
/// pieces), and one lying as deep as such a face does. What stands 4 cm before the pool is seen whole over it; and with no
/// pool the patch is as it was.
#[test]
fn an_effect_on_a_raised_mark_is_seen_over_it() {
    const UNIT: f32 = 1.0 / 256.0;
    let mut r = with_colours();
    for (name, p) in [("wall", solid(200, 200, 200)), ("patch", see_through(160, 160, 160)), ("board", solid(160, 160, 160)), ("dim", see_through(64, 64, 64))] {
        add_picture(&mut r, &format!("pictures3d/{name}"), &p);
    }
    // The patch: its left edge a unit and a half under the wall, its right as far over it.
    let slant = 1.5 * UNIT;
    let patch = [[-0.4, -0.4, slant], [0.4, -0.4, -slant], [-0.4, 0.4, slant], [0.4, 0.4, -slant]];
    for (name, on) in [
        ("patch", [(patch, "patch", 0, true)]),
        ("laid", [(facing(0.0, 0.0, UNIT, 0.4), "board", 2, false)]),
        ("deep", [(facing(0.0, 0.0, 3.0 * UNIT, 0.4), "board", 2, false)]),
    ] {
        add_mesh(&mut r, &format!("meshes/{name}"), &wall_with(&on));
    }
    let post = coloured_square(&mut r, "red", 0.04);
    let (w, h) = (256, 192);
    let mut looked = 0;
    for (n, (turn, far)) in [(0.0, 1.5), (0.6, 2.0), (-0.9, 2.5), (1.2, 3.0), (-1.3, 4.0), (0.3, 8.0), (1.0, 5.0)].into_iter().enumerate() {
        let world = Transform { rotation: about_y(turn), ..at(0.1, 0.05 * n as f32 - 0.1, far) };
        let place = |p: [f32; 3]| world.apply(p);
        for (name, depth, in_room) in [("patch", 0.0, true), ("patch", 0.0, false), ("laid", 0.0, true), ("deep", 3.0 * UNIT, true)] {
            // (The pool to the right of the patch's middle, from 0.6 of the way over it out onto the wall.)
            let shape = Shape::Decal { corners: facing(0.4, 0.0, depth, 0.5).map(place), places: [[0.0; 2]; 4] };
            let pool: Vec<Item> = [Blend::Subtract, Blend::Subtract, Blend::Add]
                .into_iter()
                .enumerate()
                .map(|(k, blend)| Item { id: Id(10 + k as u64), picture: PictureName::new("pictures3d/dim"), blend, ..plain_item(shape) })
                .collect();
            // (Two things 4 cm before it: one over the patch, one over the wall.)
            let posts = [0.2, 0.7].map(|x| Transform { translation: place([x, 0.0, -0.04]), ..world });
            let mut f = frame(posts.iter().enumerate().map(|(k, t)| model(20 + k as u64, &post, *t)).collect());
            let mesh = MeshName::new(&format!("meshes/{name}"));
            if in_room {
                f.rooms.push(engine::scene::Room { id: Id(1), mesh, world, groups: vec![0] });
            } else {
                f.models.push(Model { id: Id(1), mesh, world, look: Look::default(), cut: false });
            }
            let bare = draw(&mut r, &f, None, w, h, FLOAT);
            f.items = pool;
            let d = draw(&mut r, &f, None, w, h, FLOAT);
            d.save(&format!("pool-on-{name}-{in_room}-{n}"));
            // (A pixel at each edge, and how far beside its place on the wall what lies a few units off it is seen.)
            let edge = (0.012 * far + 0.012) / f32::cos(turn);
            for (i, j) in (0..60).flat_map(|i| (0..40).map(move |j| (i, j))) {
                let p = [i as f32 * 0.025 - 0.5, j as f32 * 0.03 - 0.6];
                // How far inside a square round (`x`, 0) a place is (below 0: outside).
                let inside = |x: f32, half: f32| (half - (p[0] - x).abs()).min(half - p[1].abs());
                let (on_patch, on_pool, at_post) = (inside(0.0, 0.4), inside(0.4, 0.5), inside(0.2, 0.04).max(inside(0.7, 0.04)));
                // (A post is seen beside the place it stands before.)
                if on_patch.abs() < edge || on_pool.abs() < edge || at_post > -(0.16 + edge) {
                    continue;
                }
                let v = place([p[0], p[1], 0.0]);
                let (x, y) = pixel_of(v, w, h);
                if v[2] < 0.2 || x >= w || y >= h {
                    continue;
                }
                let ground = if on_patch > 0.0 { 160.0 } else { 200.0 };
                assert!(close(bare.rgb(x, y), [in_light(ground); 3], 0.004), "{name}, turned {turn}, {far} m: no pool, {p:?}: {:?}", bare.rgb(x, y));
                let want = if on_pool > 0.0 { ground - 64.0 } else { ground };
                // (A step of the screen's 255 for the three passes' own roundings.)
                assert!(close(d.rgb(x, y), [in_light(want); 3], 0.006), "{name} (a room's: {in_room}), turned {turn}, {far} m: at {p:?} {:?}, not {}", d.rgb(x, y), in_light(want));
                looked += usize::from(on_patch > 0.0 && on_pool > 0.0);
            }
            for t in &posts {
                let (x, y) = pixel_of(t.translation, w, h);
                assert!(close(d.rgb(x, y), bare.rgb(x, y), 0.002) && d.rgb(x, y)[0] > 0.5, "{name}, turned {turn}, {far} m: what stands before the pool: {:?}", d.rgb(x, y));
            }
        }
    }
    assert!(looked > 1500, "{looked} places looked at");
}

/// A light drawn by the game's order alone (`Frame::hand_item_in_order`) that lies on a face drawn nearer than it lies
/// keeps the place of the order its own depth gives it, as scene.wgsl `vs_scene` works it out: being drawn nearer with
/// that face is the card's depth's matter alone. So every opaque face the game draws after it is in the order's picture
/// (renderer.rs `Scratch::order_floor`): with the floor worked out by the depth drawn nearer, a post the game draws a few
/// steps after the light was left out of it, and the light laid where the game's order hides it.
#[test]
fn a_light_in_order_on_a_raised_face_keeps_its_own_place() {
    const UNIT: f32 = 1.0 / 256.0;
    let mut r = with_colours();
    for (name, p) in [("wall", solid(200, 200, 200)), ("board", solid(160, 160, 160))] {
        add_picture(&mut r, &format!("pictures3d/{name}"), &p);
    }
    let deep = 3.0 * UNIT;
    add_mesh(&mut r, "meshes/deep", &wall_with(&[(facing(0.0, 0.0, deep, 0.4), "board", 2, false)]));
    let post = coloured_square(&mut r, "red", 0.02);
    // (Seen nearly along it, the eye 10 cm before its plane: the light is drawn a tenth nearer than it lies, 16 cm at its
    // far end, the left one.)
    let world = Transform { rotation: about_y(1.5), ..at(0.0, 0.0, 1.5) };
    let corners = facing(0.4, 0.0, deep, 0.5).map(|p| world.apply(p));
    let far = corners.iter().map(|c| c[2]).fold(f32::NEG_INFINITY, f32::max);
    // The post behind the ground there, its place a step or two of the order (3 cm each) after the light's far end's.
    let (on, depth) = (world.apply([0.1, 0.0, deep]), far - 0.04);
    let stands = at(on[0] * depth / on[2], on[1] * depth / on[2], depth);
    let mut f = frame(vec![model(20, &post, stands)]);
    f.rooms.push(engine::scene::Room { id: Id(1), mesh: MeshName::new("meshes/deep"), world, groups: vec![0] });
    let (w, h) = (512, 384);
    let (x, y) = pixel_of(stands.translation, w, h);
    let bare = draw(&mut r, &f, None, w, h, FLOAT);
    let shape = Shape::Shaded { corners, places: [[0.0; 2]; 4], colours: [[60, 60, 60]; 4] };
    f.hand_item_in_order(Item { id: Id(10), blend: Blend::Add, ..plain_item(shape) });
    let lit = draw(&mut r, &f, None, w, h, FLOAT);
    let above = (x, y - 40);
    assert_eq!(bare.rgb(x, y), bare.rgb(above.0, above.1), "the ground alone is seen");
    assert!(lit.rgb(above.0, above.1)[0] > bare.rgb(x, y)[0] + 0.1, "the light on it: {:?}", lit.rgb(above.0, above.1));
    assert_eq!(lit.rgb(x, y), bare.rgb(x, y), "none where the game draws the post after it");
}

/// A surface's see-through shape that adds (a room's, a map model's own material) is never added by the game: it draws
/// the shape as one opaque quad, each texel as it is (the fog's colour is what the game adds there: the fog's test).
#[test]
fn a_surfaces_adding_shape_is_drawn_as_one_quad() {
    let mut r = renderer();
    add_picture(&mut r, "pictures3d/grey", &solid(128, 128, 128));
    add_picture(&mut r, "pictures3d/dim", &see_through(64, 64, 64));
    add_mesh(&mut r, "meshes/wall", &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/grey", Blend::Opaque, false)], 128));
    add_mesh(&mut r, "meshes/adds", &mesh(&[square(facing(0.0, 0.0, 0.0, 0.5), 0)], vec![material("pictures3d/dim", Blend::Add, true)], 128));
    let f = frame(vec![model(1, "meshes/wall", at(0.0, 0.0, 5.0)), model(2, "meshes/adds", at(0.0, 0.0, 3.0))]);
    let d = draw(&mut r, &f, None, 64, 48, FLOAT);
    assert!(close(d.rgb(32, 24), [in_light(64.0); 3], 0.002), "its own texel, nothing added: {:?}", d.rgb(32, 24));
    assert_eq!(r.stats().passes, 2, "no blend pass (the scene and the shown pass): {:?}", r.stats());
}

/// See-through layers are laid far to near whatever order they are handed over in, as the game draws them.
#[test]
fn layered_blends_come_out_the_same_in_any_order_handed_over() {
    let mut r = renderer();
    add_picture(&mut r, "pictures3d/grey", &solid(128, 128, 128));
    add_picture(&mut r, "pictures3d/a", &see_through(200, 40, 40));
    add_picture(&mut r, "pictures3d/b", &see_through(40, 200, 90));
    add_mesh(&mut r, "meshes/wall", &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/grey", Blend::Opaque, false)], 128));
    let (layer_a, layer_b) = (glass(&mut r, "layer-a", "a", 1.0), glass(&mut r, "layer-b", "b", 1.0));
    for (blend, tag) in [(Blend::Add, "add"), (Blend::Subtract, "sub"), (Blend::Average, "avg"), (Blend::AddQuarter, "q")] {
        let (mut a, mut b) = (model(2, &layer_a, at(0.0, 0.0, 2.0)), model(3, &layer_b, at(0.0, 0.0, 3.0)));
        (a.look.blend, b.look.blend) = (blend, blend);
        let wall = model(1, "meshes/wall", at(0.0, 0.0, 5.0));
        let one = draw(&mut r, &frame(vec![wall.clone(), a.clone(), b.clone()]), None, 32, 24, FLOAT);
        let other = draw(&mut r, &frame(vec![b, a, wall]), None, 32, 24, FLOAT);
        let (x, y) = (16, 12);
        assert!(close(one.rgb(x, y), other.rgb(x, y), 0.002), "{tag}: {:?} vs {:?}", one.rgb(x, y), other.rgb(x, y));
        assert!(!close(one.rgb(x, y), [in_light(128.0); 3], 0.01), "{tag}: the layers did something");
    }
}

/// An averaged layer halves what is drawn before it (farther), never what comes after it (nearer), as the game lays
/// each shape over what the ones before it left: a glow added behind a pane of glass is halved with the wall; one in
/// front of it is added whole.
#[test]
fn an_averaged_layer_halves_only_what_lies_behind_it() {
    let mut r = renderer();
    add_picture(&mut r, "pictures3d/grey", &solid(128, 128, 128));
    add_picture(&mut r, "pictures3d/dim", &see_through(64, 64, 64));
    add_picture(&mut r, "pictures3d/bright", &see_through(255, 255, 255));
    add_mesh(&mut r, "meshes/wall", &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/grey", Blend::Opaque, false)], 128));
    let glow = glass(&mut r, "glow-dim", "dim", 1.0);
    add_mesh(&mut r, "meshes/pane", &mesh(&[square(facing(0.0, 0.0, 0.0, 1.0), 0)], vec![material("pictures3d/bright", Blend::Average, true)], 128));
    let seen = |r: &mut Renderer, glow_at: f32, pane_at: f32| {
        let mut g = model(2, &glow, at(0.0, 0.0, glow_at));
        g.look.blend = Blend::Add;
        let f = frame(vec![model(1, "meshes/wall", at(0.0, 0.0, 5.0)), g, model(3, "meshes/pane", at(0.0, 0.0, pane_at))]);
        draw(r, &f, None, 32, 24, FLOAT).rgb(16, 12)
    };
    // Behind the pane: (wall + glow + white less 4) / 2; in front: (wall + white less 4) / 2 + glow, held at white.
    let behind = seen(&mut r, 3.0, 2.0);
    assert!(close(behind, [in_light((128.0 + 64.0 + 244.0) / 2.0); 3], 0.004), "the glow behind the pane: {behind:?}");
    let in_front = seen(&mut r, 2.0, 3.0);
    assert!(close(in_front, [in_light(((128.0 + 244.0) / 2.0 + 64.0f32).min(248.0)); 3], 0.004), "the glow in front: {in_front:?}");
}

/// The game holds a sum at white: white with two white glows added over it is white, never past it.
#[test]
fn a_sum_past_white_is_held_at_white() {
    let mut r = renderer();
    add_picture(&mut r, "pictures3d/white", &solid(255, 255, 255));
    add_picture(&mut r, "pictures3d/glow", &see_through(255, 255, 255));
    add_mesh(&mut r, "meshes/wall", &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/white", Blend::Opaque, false)], 128));
    let glow = glass(&mut r, "glow", "glow", 1.0);
    let mut glows = [model(2, &glow, at(0.0, 0.0, 3.0)), model(3, &glow, at(0.0, 0.0, 2.0))];
    for g in &mut glows {
        g.look.blend = Blend::Add;
    }
    let [a, b] = glows;
    let f = frame(vec![model(1, "meshes/wall", at(0.0, 0.0, 5.0)), a, b]);
    let d = draw(&mut r, &f, None, 32, 24, FLOAT);
    assert_eq!(d.rgb(16, 12), [1.0; 3], "white plus two white glows: white");
    // A shade past 128 brightens a texel up to white and no further (a corner's colour is held at 255).
    add_mesh(&mut r, "meshes/bright", &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/white", Blend::Opaque, false)], 255));
    let d = draw(&mut r, &frame(vec![model(1, "meshes/bright", at(0.0, 0.0, 5.0))]), None, 32, 24, FLOAT);
    assert_eq!(d.rgb(16, 12), [1.0; 3]);
}

/// HDR (gpu::hdr): the light past white shows above white, fitted into the room; without room, or with HDR off, the
/// picture is today's, pixel for pixel; a light layer's share shows 1 + Glow times.
#[test]
fn hdr_shows_the_light_past_white_and_nothing_else_changes() {
    use gpu::hdr::HdrOn;
    let mut r = renderer();
    if !r.gpu().hdr_planes {
        return;
    }
    add_picture(&mut r, "pictures3d/white", &solid(255, 255, 255));
    add_picture(&mut r, "pictures3d/glow", &see_through(255, 255, 255));
    add_picture(&mut r, "pictures3d/grey", &solid(96, 96, 96));
    add_mesh(&mut r, "meshes/wall", &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/white", Blend::Opaque, false)], 128));
    add_mesh(&mut r, "meshes/grey", &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/grey", Blend::Opaque, false)], 128));
    let glow = glass(&mut r, "glow", "glow", 1.0);
    let mut glows = [model(2, &glow, at(0.0, 0.0, 3.0)), model(3, &glow, at(0.0, 0.0, 2.0))];
    for g in &mut glows {
        g.look.blend = Blend::Add;
    }
    let [a, b] = glows.clone();
    let mut f = frame(vec![model(1, "meshes/wall", at(0.0, 0.0, 5.0)), a, b]);
    // A dark place: the game lays its Brightness Level grey (Level 0's).
    f.environment.brightness = 4.0 / 255.0;
    let today = draw(&mut r, &f, None, 32, 24, FLOAT);
    assert_eq!(today.rgb(16, 12), [1.0; 3]);
    let mut look = engine::hdr::ProfileLook::from_settings(&engine::settings::Settings::default(), "dark");
    look.places.clear();
    look.general = { let mut l = look.general.clone(); l.bright_surfaces = 0.0; l.lit = [engine::hdr::Lit { strength: 0.0, reach: 75.0, softness: 50.0 }; 6]; l };
    // No room above white: today's picture.
    r.set_hdr(Some(HdrOn { headroom: 1.0, look: look.clone() }));
    assert_eq!(draw(&mut r, &f, None, 32, 24, FLOAT).bytes, today.bytes);
    // Room 4: white and two white glows, three times white, on the curve continued, fitted into the room.
    r.set_hdr(Some(HdrOn { headroom: 4.0, look: look.clone() }));
    let hdr = draw(&mut r, &f, None, 32, 24, FLOAT);
    let past = hdr.rgb(16, 12)[0];
    let l = ((3.0f32 + 0.055) / 1.055).powf(2.4);
    let fitted = 1.0 + (l - 1.0) * 3.0 / (l - 1.0 + 3.0);
    assert!((past - fitted).abs() < 0.01, "{past} against {fitted}");
    // Off again: today's picture.
    r.set_hdr(None);
    assert_eq!(draw(&mut r, &f, None, 32, 24, FLOAT).bytes, today.bytes);
    // A glow over grey, a light layer of Glow 2: its share three times; the grey beside it as it was.
    let [mut a, _] = glows;
    a.look.light = Some("fire");
    let mut g = frame(vec![model(1, "meshes/grey", at(0.0, 0.0, 5.0)), a]);
    g.environment.brightness = 4.0 / 255.0;
    let plain = draw(&mut r, &g, None, 32, 24, FLOAT);
    let mut glowing = look.clone();
    glowing.general.glow[1] = 2.0;
    r.set_hdr(Some(HdrOn { headroom: 4.0, look: glowing }));
    let lit = draw(&mut r, &g, None, 32, 24, FLOAT);
    assert!(lit.rgb(16, 12)[0] > plain.rgb(16, 12)[0] + 0.5, "{:?} against {:?}", lit.rgb(16, 12), plain.rgb(16, 12));
    assert_eq!(lit.rgb(1, 1), plain.rgb(1, 1), "outside the glow");
    r.set_hdr(None);
}

/// HDR's light past white is worked out against this picture's own 3D, whatever sizes the picture had while HDR was
/// not drawn: drawn at a size, then twice at other sizes with HDR off (Cmd+F there and back), then with HDR on again,
/// the picture is the one a renderer that never left that size draws.
#[test]
fn hdr_reads_this_pictures_3d_after_sizes_changed_without_it() {
    use gpu::hdr::HdrOn;
    let made = |r: &mut Renderer| {
        add_picture(r, "pictures3d/white", &solid(255, 255, 255));
        add_picture(r, "pictures3d/glow", &see_through(255, 255, 255));
        add_picture(r, "pictures3d/grey", &solid(96, 96, 96));
        add_mesh(r, "meshes/wall", &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/white", Blend::Opaque, false)], 128));
        add_mesh(r, "meshes/grey", &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/grey", Blend::Opaque, false)], 128));
        glass(r, "glow", "glow", 1.0)
    };
    let mut r = renderer();
    if !r.gpu().hdr_planes {
        return;
    }
    let glow = made(&mut r);
    let mut glows = [model(2, &glow, at(0.0, 0.0, 3.0)), model(3, &glow, at(0.0, 0.0, 2.0))];
    for g in &mut glows {
        g.look.blend = Blend::Add;
    }
    let [a, b] = glows;
    // White and two white glows over it: three times white, at the game's white in the 3D.
    let mut lit = frame(vec![model(1, "meshes/wall", at(0.0, 0.0, 5.0)), a, b]);
    lit.environment.brightness = 4.0 / 255.0;
    // A grey wall, far below white.
    let mut grey = frame(vec![model(1, "meshes/grey", at(0.0, 0.0, 5.0))]);
    grey.environment.brightness = 4.0 / 255.0;
    let mut look = engine::hdr::ProfileLook::from_settings(&engine::settings::Settings::default(), "dark");
    look.places.clear();
    look.general = { let mut l = look.general.clone(); l.bright_surfaces = 0.0; l.lit = [engine::hdr::Lit { strength: 0.0, reach: 75.0, softness: 50.0 }; 6]; l };
    assert!(look.general.game_light, "the game's light past white on, as in his profile");
    let on = HdrOn { headroom: 4.0, look };
    r.set_hdr(Some(on.clone()));
    draw(&mut r, &grey, None, 32, 24, FLOAT);
    r.set_hdr(None);
    draw(&mut r, &grey, None, 16, 12, FLOAT);
    draw(&mut r, &grey, None, 32, 24, FLOAT);
    r.set_hdr(Some(on.clone()));
    let after = draw(&mut r, &lit, None, 32, 24, FLOAT);
    let mut fresh = renderer();
    assert_eq!(made(&mut fresh), glow);
    fresh.set_hdr(Some(on));
    let right = draw(&mut fresh, &lit, None, 32, 24, FLOAT);
    assert_eq!(after.rgb(16, 12), right.rgb(16, 12), "the light past white against this picture's 3D, not an old one");
    assert_eq!(after.bytes, right.bytes);
}

/// A place's flat added model (the game's flat add mode: the carousel's lights, the boiler room's lamps) is the light
/// the game says its place's are (`Frame::added_light`; Version 1's light.rs `model`): under HDR its share shows 1 +
/// Glow times and nothing beside it changes. It is HDR's alone: with HDR off the picture is the same with it or
/// without, whatever the Effects row says (the effects' area does not take it).
#[test]
fn a_places_flat_added_model_is_a_light_of_hdrs_alone() {
    use gpu::hdr::HdrOn;
    use gpu::picture::{Effects, Picture as Shown};
    let mut r = renderer();
    if !r.gpu().hdr_planes {
        return;
    }
    add_picture(&mut r, "pictures3d/grey", &solid(96, 96, 96));
    add_picture(&mut r, "pictures3d/lamp", &see_through(120, 80, 16));
    add_mesh(&mut r, "meshes/grey", &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/grey", Blend::Opaque, false)], 128));
    let lamp = Material { flat: true, ..material("pictures3d/lamp", Blend::Add, true) };
    add_mesh(&mut r, "meshes/lamp", &mesh(&[square(facing(0.0, 0.0, 0.0, 1.0), 0)], vec![lamp], 128));
    let scene = |light: Option<&'static str>| {
        let mut f = frame(vec![model(1, "meshes/grey", at(0.0, 0.0, 5.0)), model(2, "meshes/lamp", at(0.0, 0.0, 3.0))]);
        f.environment.brightness = 4.0 / 255.0;
        f.added_light = light;
        f
    };
    // HDR off: the same picture with the light said or not, in every value of Effects.
    for effects in [Effects::Full, Effects::Dither, Effects::Fine, Effects::Large] {
        r.set_picture(Shown { effects, ..Shown::PLAIN });
        let unsaid = draw(&mut r, &scene(None), None, 64, 48, FLOAT);
        assert_eq!(draw(&mut r, &scene(Some("carousel")), None, 64, 48, FLOAT).bytes, unsaid.bytes, "HDR off, {effects:?}");
    }
    r.set_picture(Shown::PLAIN);
    let mut look = engine::hdr::ProfileLook::from_settings(&engine::settings::Settings::default(), "dark");
    look.places.clear();
    look.general.bright_surfaces = 0.0;
    look.general.lit = [engine::hdr::Lit { strength: 0.0, reach: 75.0, softness: 50.0 }; 6];
    look.general.glow.fill(0.0);
    look.general.glow[engine::hdr::KINDS.iter().position(|k| *k == "carousel").unwrap()] = 2.0;
    r.set_hdr(Some(HdrOn { headroom: 4.0, look }));
    let unsaid = draw(&mut r, &scene(None), None, 64, 48, FLOAT);
    let said = draw(&mut r, &scene(Some("carousel")), None, 64, 48, FLOAT);
    // The lamp's red over the grey: its share three times; the wall beside it as it was. Another place's light, with
    // no Glow here: as unsaid.
    assert!(said.rgb(32, 24)[0] > unsaid.rgb(32, 24)[0] * 1.5, "{:?} against {:?}", said.rgb(32, 24), unsaid.rgb(32, 24));
    assert_eq!(said.rgb(2, 2), unsaid.rgb(2, 2), "beside the lamp");
    assert_eq!(draw(&mut r, &scene(Some("tv-light")), None, 64, 48, FLOAT).bytes, unsaid.bytes);
    r.set_hdr(None);
}

/// A 2D draw added as a light (`Canvas::add_light`: the Flauros' glow over the screen, the lock's lit disc, the last
/// fight's beams): under HDR what it adds to the picture shows 1 + Glow times, nothing beside it changes, and what a
/// later 2D draw covers of it is not lifted. Its kind is the newest in its pixels (Version 1's rule): over a 3D
/// light, the pixel's whole share shows by the 2D light's Glow (none: no lift there, the 3D light's neither). With
/// HDR off the picture is the same as with the draw added plainly.
#[test]
fn a_2d_draw_added_as_a_light_is_lifted_under_hdr() {
    use gpu::hdr::HdrOn;
    let mut r = renderer();
    if !r.gpu().hdr_planes {
        return;
    }
    add_picture(&mut r, "pictures3d/grey", &solid(96, 96, 96));
    add_mesh(&mut r, "meshes/grey", &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/grey", Blend::Opaque, false)], 128));
    let mut f = frame(vec![model(1, "meshes/grey", at(0.0, 0.0, 5.0))]);
    f.environment.brightness = 4.0 / 255.0;
    let glow = Draw {
        layer: 8,
        blend: draw2d::Blend::Add,
        dither: false,
        kind: DrawKind(0),
        shape: draw2d::Shape::Fill { rect: rect(120, 80, 80, 60), rgb: Rgb { r: 90, g: 40, b: 10 } },
    };
    let cover = Draw { layer: 2, blend: draw2d::Blend::Opaque, shape: draw2d::Shape::Fill { rect: rect(120, 80, 30, 60), rgb: Rgb { r: 200, g: 200, b: 200 } }, ..glow };
    let canvas = |light: bool| {
        let mut c = Canvas::new(Screen { width: 320, height: 224 });
        if light { c.add_light(glow, "flauros") } else { c.add(glow) }
        c.add(cover);
        c
    };
    let (plain, light) = (canvas(false), canvas(true));
    assert_eq!(draw(&mut r, &f, Some(&light), 64, 48, FLOAT).bytes, draw(&mut r, &f, Some(&plain), 64, 48, FLOAT).bytes, "HDR off");
    let mut look = engine::hdr::ProfileLook::from_settings(&engine::settings::Settings::default(), "dark");
    look.places.clear();
    look.general.bright_surfaces = 0.0;
    look.general.lit = [engine::hdr::Lit { strength: 0.0, reach: 75.0, softness: 50.0 }; 6];
    look.general.glow.fill(0.0);
    look.general.glow[engine::hdr::KINDS.iter().position(|k| *k == "flauros").unwrap()] = 2.0;
    r.set_hdr(Some(HdrOn { headroom: 4.0, look }));
    let plainly = draw(&mut r, &f, Some(&plain), 64, 48, FLOAT);
    let lit = draw(&mut r, &f, Some(&light), 64, 48, FLOAT);
    assert!(lit.rgb(35, 24)[0] > plainly.rgb(35, 24)[0] * 1.5, "{:?} against {:?}", lit.rgb(35, 24), plainly.rgb(35, 24));
    assert_eq!(lit.rgb(2, 2), plainly.rgb(2, 2), "beside the glow");
    assert_eq!(lit.rgb(26, 24), plainly.rgb(26, 24), "under the cover");
    // Over a 3D light of the Flauros' kind (Glow 2), a 2D light of a kind with no Glow: no lift in its pixels.
    let beam = Item { blend: Blend::Add, ..plain_item(Shape::Shaded { corners: facing(0.0, 0.0, 3.0, 1.0), places: [[0.0; 2]; 4], colours: [[90, 40, 10]; 4] }) };
    f.hand_light(beam, "flauros");
    let mut over = Canvas::new(Screen { width: 320, height: 224 });
    over.add_light(glow, "lock");
    let mut plain_over = Canvas::new(Screen { width: 320, height: 224 });
    plain_over.add(glow);
    let (newest, under) = (draw(&mut r, &f, Some(&over), 64, 48, FLOAT), draw(&mut r, &f, Some(&plain_over), 64, 48, FLOAT));
    assert!(newest.rgb(35, 24)[0] < under.rgb(35, 24)[0] * 0.8, "{:?} against {:?}", newest.rgb(35, 24), under.rgb(35, 24));
    r.set_hdr(None);
}

/// Bright surfaces in a dark place: the game adds its Brightness Level's grey over the whole screen as a 2D draw, and
/// under it the world's bright surface stays the world's (Version 1's Brightness quad keeps the pixel's world bit), so
/// Bright surfaces lifts it. Any other added 2D draw over the world makes the pixel 2D's (no lift). With HDR off the
/// picture is the same whether the grey is tagged or not.
#[test]
fn bright_surfaces_lift_the_world_under_the_brightness_levels_grey() {
    use gpu::hdr::HdrOn;
    let mut r = renderer();
    if !r.gpu().hdr_planes {
        return;
    }
    add_picture(&mut r, "pictures3d/pale", &solid(200, 200, 200));
    add_mesh(&mut r, "meshes/pale", &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/pale", Blend::Opaque, false)], 128));
    let mut f = frame(vec![model(1, "meshes/pale", at(0.0, 0.0, 5.0))]);
    // Level 3's grey, laid as the game lays it (game map::lay_grey): added over the screen, dithered.
    f.environment.brightness = 28.0 / 255.0;
    let grey_kind = DrawKind(160);
    let grey = Draw {
        layer: 18,
        blend: draw2d::Blend::Add,
        dither: true,
        kind: grey_kind,
        shape: draw2d::Shape::Fill { rect: rect(0, 0, 320, 224), rgb: Rgb { r: 28, g: 28, b: 28 } },
    };
    let canvas = |tagged: bool| {
        let mut c = Canvas::new(Screen { width: 320, height: 224 });
        c.add(grey);
        c.grey = tagged.then_some(grey_kind);
        c
    };
    let (tagged, untagged) = (canvas(true), canvas(false));
    assert_eq!(draw(&mut r, &f, Some(&tagged), 64, 48, FLOAT).bytes, draw(&mut r, &f, Some(&untagged), 64, 48, FLOAT).bytes, "HDR off");
    let mut look = engine::hdr::ProfileLook::from_settings(&engine::settings::Settings::default(), "dark");
    look.places.clear();
    look.general.lit = [engine::hdr::Lit { strength: 0.0, reach: 75.0, softness: 50.0 }; 6];
    look.general.glow.fill(0.0);
    look.general.bright_surfaces = 0.0;
    r.set_hdr(Some(HdrOn { headroom: 4.0, look: look.clone() }));
    let flat = draw(&mut r, &f, Some(&tagged), 64, 48, FLOAT);
    look.general.bright_surfaces = 4.0;
    r.set_hdr(Some(HdrOn { headroom: 4.0, look }));
    let lifted = draw(&mut r, &f, Some(&tagged), 64, 48, FLOAT);
    assert!(flat.rgb(32, 24)[0] > 0.3, "the surface above the knee: {:?}", flat.rgb(32, 24));
    assert!(lifted.rgb(32, 24)[0] > flat.rgb(32, 24)[0] * 1.5, "{:?} against {:?}", lifted.rgb(32, 24), flat.rgb(32, 24));
    assert_eq!(draw(&mut r, &f, Some(&untagged), 64, 48, FLOAT).rgb(32, 24), flat.rgb(32, 24), "an added 2D draw that is not the grey");
    r.set_hdr(None);
}

/// An item handed over as a light of HDR's alone (`Frame::hand_light`: the light's shine on water, the Flauros' beam):
/// under HDR its share shows 1 + Glow times; with HDR off the picture is the same as with the item handed plainly,
/// whatever the Effects row says (the effects' area does not take it).
#[test]
fn an_item_handed_as_hdrs_light_alone_is_lifted_and_leaves_the_effects_area() {
    use gpu::hdr::HdrOn;
    use gpu::picture::{Effects, Picture as Shown};
    let mut r = renderer();
    if !r.gpu().hdr_planes {
        return;
    }
    add_picture(&mut r, "pictures3d/grey", &solid(96, 96, 96));
    add_mesh(&mut r, "meshes/grey", &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/grey", Blend::Opaque, false)], 128));
    let beam = || Item { blend: Blend::Add, ..plain_item(Shape::Shaded { corners: facing(0.0, 0.0, 3.0, 1.0), places: [[0.0; 2]; 4], colours: [[90, 40, 10]; 4] }) };
    let scene = |light: bool| {
        let mut f = frame(vec![model(1, "meshes/grey", at(0.0, 0.0, 5.0))]);
        f.environment.brightness = 4.0 / 255.0;
        if light { f.hand_light(beam(), "flauros") } else { f.hand_item(beam()) }
        f
    };
    for effects in [Effects::Full, Effects::Dither, Effects::Fine, Effects::Large] {
        r.set_picture(Shown { effects, ..Shown::PLAIN });
        let plainly = draw(&mut r, &scene(false), None, 64, 48, FLOAT);
        assert_eq!(draw(&mut r, &scene(true), None, 64, 48, FLOAT).bytes, plainly.bytes, "HDR off, {effects:?}");
    }
    r.set_picture(Shown::PLAIN);
    let mut look = engine::hdr::ProfileLook::from_settings(&engine::settings::Settings::default(), "dark");
    look.places.clear();
    look.general.bright_surfaces = 0.0;
    look.general.lit = [engine::hdr::Lit { strength: 0.0, reach: 75.0, softness: 50.0 }; 6];
    look.general.glow.fill(0.0);
    look.general.glow[engine::hdr::KINDS.iter().position(|k| *k == "flauros").unwrap()] = 2.0;
    r.set_hdr(Some(HdrOn { headroom: 4.0, look }));
    let plainly = draw(&mut r, &scene(false), None, 64, 48, FLOAT);
    let lit = draw(&mut r, &scene(true), None, 64, 48, FLOAT);
    assert!(lit.rgb(32, 24)[0] > plainly.rgb(32, 24)[0] * 1.5, "{:?} against {:?}", lit.rgb(32, 24), plainly.rgb(32, 24));
    assert_eq!(lit.rgb(2, 2), plainly.rgb(2, 2), "beside the beam");
    r.set_hdr(None);
}

/// Dust in the air (`Frame::hand_dust_in_order`: the Twinfeeler's) over a dark place's surfaces: under HDR what it lies
/// over is lifted as without it, and its own light laid over that as today's picture has it. So sand under the knee is
/// today's dusted sand, not lifted for the dust's light; a bright surface under it is never darker than without it, nor
/// brighter by more than white; the faintest dust changes next to nothing (no edge where a cloud ends); and its overlaid
/// pieces count together. With HDR off it is any added item.
#[test]
fn dust_is_not_lifted_by_hdr_nor_what_it_lies_over_dimmed() {
    use gpu::hdr::HdrOn;
    let mut r = renderer();
    if !r.gpu().hdr_planes {
        return;
    }
    for (name, c) in [("pale", [215, 190, 150]), ("sand", [120, 100, 80])] {
        add_picture(&mut r, &format!("pictures3d/{name}"), &solid(c[0], c[1], c[2]));
        add_mesh(&mut r, &format!("meshes/{name}"), &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material(&format!("pictures3d/{name}"), Blend::Opaque, false)], 128));
    }
    let grey_kind = DrawKind(160);
    let mut canvas = Canvas::new(Screen { width: 320, height: 224 });
    let grey = draw2d::Shape::Fill { rect: rect(0, 0, 320, 224), rgb: Rgb { r: 28, g: 28, b: 28 } };
    canvas.add(Draw { layer: 18, blend: draw2d::Blend::Add, dither: true, kind: grey_kind, shape: grey });
    canvas.grey = Some(grey_kind);
    // The pale wall left of the middle, the sand right of it, and before both the dust's pieces, each of a colour.
    let scene = |dust: &[[u8; 3]], said: bool| {
        let mut f = frame(vec![model(1, "meshes/pale", at(-9.0, 0.0, 5.0)), model(2, "meshes/sand", at(9.0, 0.0, 5.0))]);
        f.environment.brightness = 28.0 / 255.0;
        for (k, &c) in dust.iter().enumerate() {
            let shape = Shape::Shaded { corners: facing(0.0, 0.0, 3.0, 9.0), places: [[0.0; 2]; 4], colours: [c; 4] };
            let piece = Item { id: Id(10 + k as u64), blend: Blend::Add, ..plain_item(shape) };
            if said { f.hand_dust_in_order(piece) } else { f.hand_item_in_order(piece) }
        }
        f
    };
    let thick = [[60, 48, 37], [94, 75, 57]];
    let show = |r: &mut Renderer, f: &Frame| {
        let d = draw(r, f, Some(&canvas), 64, 48, FLOAT);
        [d.rgb(16, 24), d.rgb(48, 24)]
    };
    assert_eq!(show(&mut r, &scene(&thick, true)), show(&mut r, &scene(&thick, false)), "HDR off");
    let mut look = engine::hdr::ProfileLook::from_settings(&engine::settings::Settings::default(), "dark");
    look.places.clear();
    look.general.lit = [engine::hdr::Lit { strength: 0.0, reach: 75.0, softness: 50.0 }; 6];
    look.general.glow.fill(0.0);
    look.general.game_light = true;
    look.general.bright_surfaces = 0.0;
    r.set_hdr(Some(HdrOn { headroom: 16.0, look: look.clone() }));
    let today = show(&mut r, &scene(&thick, true));
    look.general.bright_surfaces = 4.0;
    r.set_hdr(Some(HdrOn { headroom: 16.0, look: look.clone() }));
    let [pale, sand] = show(&mut r, &scene(&[], true));
    let [dusted_pale, dusted_sand] = show(&mut r, &scene(&thick, true));
    let lifted = show(&mut r, &scene(&thick, false));
    assert!(pale[0] > 1.5 && sand[0] < 0.3, "a lifted surface and one under the knee: {pale:?} {sand:?}");
    assert!(lifted[1][0] > dusted_sand[0] * 1.5, "any other add's light is lifted with the surface's: {:?} against {dusted_sand:?}", lifted[1]);
    assert!(close(dusted_sand, today[1], 0.01), "the sand as today's under the dust: {dusted_sand:?}, not {:?}", today[1]);
    // (A step or two of the screen's 255 for the roundings of the surface's light with the dust and without.)
    for k in 0..3 {
        let step = pale[k] * 0.03;
        assert!(dusted_pale[k] > pale[k] - step && dusted_pale[k] < pale[k] + 1.0, "the pale wall as without the dust, and the dust: {dusted_pale:?} over {pale:?}");
    }
    let faint = show(&mut r, &scene(&[[2, 2, 1]], true));
    assert!(close(faint[0], pale, 0.05) && close(faint[1], sand, 0.02), "where a cloud ends: {faint:?} against {pale:?} {sand:?}");
    // Without the game's light the drawing keeps nothing past white, so what lies under the dust is not known there: the
    // dust is any added light then, never a dark patch on what is lifted beside it.
    r.set_hdr(Some(HdrOn { headroom: 16.0, look: { look.general.game_light = false; look } }));
    let bare = show(&mut r, &scene(&[], true));
    let dusted = show(&mut r, &scene(&thick, true));
    assert!((0..3).all(|k| dusted[0][k] > bare[0][k] * 0.97), "Game light off, the pale wall under the dust: {dusted:?} against {bare:?}");
    assert_eq!(dusted, show(&mut r, &scene(&thick, false)), "Game light off: as any other add");
    r.set_hdr(None);
}

#[test]
fn clear_texels_are_cut_out_and_shades_multiply_the_picture() {
    let mut r = with_colours();
    // A picture of two texels: solid red, then clear.
    add_picture(&mut r, "pictures3d/half", &picture(2, 1, &[[255, 0, 0, draw2d::Texel::SOLID], [0, 0, 0, draw2d::Texel::CLEAR]]));
    let s = Square { corners: facing(0.0, 0.0, 0.0, 1.0), material: 0, bones: [0; 4], texels: [2.0, 1.0] };
    add_mesh(&mut r, "meshes/half", &mesh(&[s], vec![material("pictures3d/half", Blend::Opaque, false)], 128));
    let back = coloured_square(&mut r, "green", 9.0);
    let f = frame(vec![model(1, "meshes/half", at(0.0, 0.0, 3.0)), model(2, &back, at(0.0, 0.0, 6.0))]);
    let (w, h) = (64, 48);
    let d = draw(&mut r, &f, None, w, h, SRGB);
    let (lx, ly) = pixel_of([-0.5, 0.0, 3.0], w, h);
    let (rx, ry) = pixel_of([0.5, 0.0, 3.0], w, h);
    assert_eq!((d.rgb(lx, ly), d.rgb(rx, ry)), (RED, GREEN), "the clear texel shows what is behind");
    // Shade 64 halves a white texel (in the game's values: half of its white, 124, at its 5 bits: 120).
    add_mesh(&mut r, "meshes/shaded", &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/white", Blend::Opaque, false)], 64));
    let d = draw(&mut r, &frame(vec![model(1, "meshes/shaded", at(0.0, 0.0, 3.0))]), None, w, h, SRGB);
    let c = d.rgb(32, 24);
    assert!(close(c, [byte(120.0); 3], 1.0), "{c:?}");
    // A look's fade dims toward black (0.5: half).
    let mut m = model(1, "meshes/shaded", at(0.0, 0.0, 3.0));
    m.look.fade = 0.5;
    let d = draw(&mut r, &frame(vec![m]), None, w, h, FLOAT);
    assert!(close(d.rgb(32, 24), [in_light(laid(62.0, false)); 3], 0.002), "{:?}", d.rgb(32, 24));
}

// ---- The camera ----

#[test]
fn the_camera_frames_the_scene_as_the_original_and_keeps_the_aspect() {
    let mut r = with_colours();
    let dot = coloured_square(&mut r, "red", 0.05);
    // A camera somewhere, turned: a point 1 m right, 0.5 m down and 4 m ahead of it.
    let turned = Camera { world: Transform { rotation: about_y(0.7), translation: [3.0, -1.0, 2.0] }, ..camera() };
    let place = turned.world.apply([1.0, 0.5, 4.0]);
    let f = Frame { camera: turned, models: vec![model(1, &dot, Transform { rotation: about_y(0.7), translation: place })], ..Frame::default() };
    // The original: 1 x 224 / 4 = 56 pixels right of 160 (of 320), 0.5 x 3822/4096 x 56 = 26.1 below 112 (of 224).
    let (w, h) = (320, 240);
    let d = draw(&mut r, &f, None, w, h, SRGB);
    d.save("camera-dot");
    let (x, y) = (216, ((112.0 + 0.5 * camera::PICTURE_ASPECT * 56.0) * 240.0 / 224.0) as u32);
    assert_eq!(d.rgb(x, y), RED, "the dot where the original puts it");
    assert_eq!(d.rgb(x + 6, y), BLACK);
    assert_eq!(d.rgb(x, y + 6), BLACK);
    // A wide output: the original's framing, with bars beside it.
    let wall = coloured_square(&mut r, "blue", 50.0);
    let f = frame(vec![model(1, &wall, at(0.0, 0.0, 5.0))]);
    let d = draw(&mut r, &f, None, 160, 90, SRGB);
    d.save("framing-original");
    assert_eq!((d.rgb(5, 45), d.rgb(80, 45), d.rgb(155, 45)), (BLACK, BLUE, BLACK), "bars beside the 4:3 picture");
}

// ---- Effects ----

#[test]
fn effects_are_drawn_in_3d() {
    let mut r = with_colours();
    add_picture(&mut r, "pictures3d/glow", &see_through(255, 255, 255));
    let wall = coloured_square(&mut r, "blue", 50.0);
    let places = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    let item = |id: u64, shape: Shape, picture: &str, blend: Blend| Item {
        id: Id(id),
        shape,
        picture: PictureName::new(picture),
        colour: [1.0; 3],
        blend,
        dither: false,
        mark: None,
        bands: None,
        lit: false,
        nearer: 0.0,
        ordered_at: None,
        ordered_nearer: None,
        layer: 0,
        cut: false,
        flame: false,
        light: None,
    };
    let (w, h) = (64, 48);
    let mut f = frame(vec![model(1, &wall, at(0.0, 0.0, 6.0))]);
    f.items = vec![
        item(1, Shape::Sprite { place: [-1.0, 0.0, 4.0], size: [0.6, 0.6], places, from_corner: false }, "pictures3d/red", Blend::Opaque),
        item(2, Shape::Decal { corners: facing(1.0, 0.0, 4.0, 0.3), places }, "pictures3d/glow", Blend::Add),
        item(3, Shape::Streak { from: [0.0, -1.0, 4.0], to: [0.0, -0.4, 4.0], width: 0.3, places, colours: [[128; 3]; 2] }, "pictures3d/green", Blend::Opaque),
        // Behind the wall: hidden.
        item(4, Shape::Sprite { place: [0.0, 1.0, 8.0], size: [2.0, 2.0], places, from_corner: false }, "pictures3d/red", Blend::Opaque),
    ];
    let d = draw(&mut r, &f, None, w, h, SRGB);
    d.save("effects");
    let p = |x, y, z| {
        let (px, py) = pixel_of([x, y, z], w, h);
        d.rgb(px, py)
    };
    assert_eq!(p(-1.0, 0.0, 4.0), RED, "the sprite");
    assert_eq!(p(1.0, 0.0, 4.0), [255.0, 255.0, 255.0], "the decal adds white to blue: white, as the original held it");
    assert_eq!(p(0.0, -0.7, 4.0), GREEN, "the streak");
    assert_eq!(p(0.0, 0.75, 6.0), BLUE, "the sprite behind the wall is hidden");
}

/// A square effect with no picture: Opaque (the renderer's white) `shape`.
fn plain_item(shape: Shape) -> Item {
    Item { id: Id(1), shape, picture: PictureName::new(""), colour: [1.0; 3], blend: Blend::Opaque, dither: false, mark: None, bands: None, lit: false, nearer: 0.0, ordered_at: None, ordered_nearer: None, layer: 0, cut: false, flame: false, light: None }
}

/// A shaded quad takes one colour at each corner, spread across it: the corner's colour byte 128 is the
/// picture as it is (the water's sheets; the ring on the water).
#[test]
fn a_shaded_quad_takes_a_colour_at_each_corner() {
    let colours = [[128, 0, 0], [128, 0, 0], [0, 0, 128], [0, 0, 128]];
    let places = [[0.0; 2]; 4];
    let (w, h) = (64, 48);
    {
        let look = "the game's";
        let mut r = with_colours();
        let mut f = frame(vec![]);
        f.items = vec![plain_item(Shape::Shaded { corners: facing(0.0, 0.0, 4.0, 2.0), places, colours })];
        let d = draw(&mut r, &f, None, w, h, SRGB);
        let at = |y: f32| {
            let (px, py) = pixel_of([0.0, y, 4.0], w, h);
            d.rgb(px, py)
        };
        // The red corners at the top of the screen (y up), the blue ones at the bottom: an untextured shape's bytes as they are.
        let (top, bottom, middle) = (at(-1.5), at(1.5), at(0.0));
        assert!(top[0] > 80.0 && top[2] < 80.0, "{look:?}: the red corners' side: {top:?}");
        assert!(bottom[2] > 80.0 && bottom[0] < 80.0, "{look:?}: the blue corners' side: {bottom:?}");
        assert!(middle[0] > 30.0 && middle[2] > 30.0, "{look:?}: mixed between: {middle:?}");
    }
}

/// A picture the game chooses a layer of this step draws that layer on every part, whatever its material says (the
/// drains' water, baked step by step).
#[test]
fn the_game_chooses_a_baked_pictures_layer() {
    let mut r = with_colours();
    let layers = Picture { width: 1, height: 1, layers: 2, texels: vec![255, 0, 0, draw2d::Texel::SOLID, 0, 0, 255, draw2d::Texel::SOLID] };
    add_picture(&mut r, "pictures3d/wave", &layers);
    let square = coloured_square(&mut r, "wave", 50.0);
    let (w, h) = (64, 48);
    let mut f = frame(vec![model(1, &square, at(0.0, 0.0, 6.0))]);
    let shown = |f: &Frame, r: &mut Renderer| {
        let d = draw(r, f, None, w, h, SRGB);
        let (px, py) = pixel_of([0.0, 0.0, 6.0], w, h);
        d.rgb(px, py)
    };
    assert_eq!(shown(&f, &mut r), RED, "the material's own layer 0");
    f.picture_layers.push((PictureName::new("pictures3d/wave"), 1));
    assert_eq!(shown(&f, &mut r), BLUE, "the layer asked this step");
}

/// The picture lit over itself: where the game asks, the 3D picture of the step before is laid at half over this one,
/// once a game step, wherever anything was drawn, black too (the owner's choice, Nov 28: the full smear, as strong as
/// Version 1's; relit.wgsl's head); a pixel on which nothing was drawn is left as this step's; on a step that does not
/// ask nothing is laid.
#[test]
fn the_step_before_is_laid_at_half_over_this_step() {
    let (w, h) = (64, 48);
    {
        let look = "the game's";
        let mut r = with_colours();
        let red = coloured_square(&mut r, "red", 50.0);
        let blue = coloured_square(&mut r, "blue", 50.0);
        let pixel = |d: &Drawn| {
            let (px, py) = pixel_of([0.0, 0.0, 6.0], w, h);
            d.rgb(px, py)
        };
        // The step before: red, nothing asked.
        let mut before = frame(vec![model(1, &red, at(0.0, 0.0, 6.0))]);
        before.clock.step = 10;
        let d = draw(&mut r, &before, None, w, h, SRGB);
        assert_eq!(pixel(&d), RED, "{look:?}");
        // This step: blue, the step before's red laid at half over it.
        let mut now = frame(vec![model(1, &blue, at(0.0, 0.0, 6.0))]);
        now.clock.step = 11;
        now.relit = true;
        let d = draw(&mut r, &now, None, w, h, SRGB);
        let c = pixel(&d);
        assert!(c[0] > 100.0 && c[2] > 100.0, "{look:?}: half red over half blue: {c:?}");
        // A later frame of the same step lays the same held picture (the blue of this step is not taken for the held).
        let d = draw(&mut r, &now, None, w, h, SRGB);
        assert_eq!(pixel(&d), c, "{look:?}: the same step's frames lay the same picture");
        // A step that does not ask: this step's picture alone.
        let mut plain = frame(vec![model(1, &blue, at(0.0, 0.0, 6.0))]);
        plain.clock.step = 12;
        let d = draw(&mut r, &plain, None, w, h, SRGB);
        assert_eq!(pixel(&d), BLUE, "{look:?}");
        // This step's blue over the step before (`step`, which asks nothing).
        let mut over = |before: Frame, step: u64| {
            let mut before = before;
            before.clock.step = step;
            draw(&mut r, &before, None, w, h, SRGB);
            let mut next = frame(vec![model(1, &blue, at(0.0, 0.0, 6.0))]);
            next.clock.step = step + 1;
            next.relit = true;
            pixel(&draw(&mut r, &next, None, w, h, SRGB))
        };
        // Where the step before drew nothing (none of the world, so no sky: the picture as cleared) this step's stays
        // whole.
        let nothing = Frame { screen_effects: false, ..frame(vec![]) };
        assert_eq!(over(nothing, 20), BLUE, "{look:?}: the step before drew nothing on this pixel");
        // Where it drew the world's sky, black with no fog, the black is laid at half as anything drawn is: the game
        // draws its sky marked (Version 1's gfx/env.rs `draw_screen_effects`), and the console lays a marked black.
        assert_eq!(over(frame(vec![]), 30), [0.0, 0.0, 128.0], "{look:?}: the step before's black sky laid at half");
    }
}

/// The step before is laid as the game held it at white: a step that lays nothing over its scene leaves out the hold
/// after its last run of adds (renderer.rs `last_hold_left_out`), and its white with a white glow added is laid at half
/// as white, never as the sum past it.
#[test]
fn the_step_before_is_laid_as_held_at_white() {
    let (w, h) = (64, 48);
    let mut r = renderer();
    add_picture(&mut r, "pictures3d/white", &solid(255, 255, 255));
    add_picture(&mut r, "pictures3d/glow", &see_through(255, 255, 255));
    add_picture(&mut r, "pictures3d/grey", &solid(96, 96, 96));
    add_mesh(&mut r, "meshes/wall", &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/white", Blend::Opaque, false)], 128));
    add_mesh(&mut r, "meshes/grey", &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/grey", Blend::Opaque, false)], 128));
    let glow = glass(&mut r, "glow", "glow", 1.0);
    // The step before (`step`), then the next step's grey with it laid at half over.
    let laid_over = |r: &mut Renderer, before: Vec<Model>, step: u64| {
        let mut b = frame(before);
        b.clock.step = step;
        draw(r, &b, None, w, h, FLOAT);
        let mut now = frame(vec![model(1, "meshes/grey", at(0.0, 0.0, 5.0))]);
        now.clock.step = step + 1;
        now.relit = true;
        draw(r, &now, None, w, h, FLOAT).rgb(32, 24)
    };
    let white = laid_over(&mut r, vec![model(1, "meshes/wall", at(0.0, 0.0, 5.0))], 10);
    let mut g = model(2, &glow, at(0.0, 0.0, 3.0));
    g.look.blend = Blend::Add;
    let glowing = laid_over(&mut r, vec![model(1, "meshes/wall", at(0.0, 0.0, 5.0)), g], 20);
    assert!(white[0] < 1.0, "half white over grey is under white: {white:?}");
    assert_eq!(glowing, white, "white and a white glow are laid as white");
}

/// The trail the game leaves on the picture (`Frame::feedback`): the step before laid at half, less the
/// black the last step's fade took off the picture; and then the floor: a dark pixel raised to the game's grey, and a
/// bright one left alone (the game's subtract and add rectangles of one grey).
#[test]
fn the_trail_lays_the_step_before_darkened_and_holds_a_floor() {
    let (w, h) = (64, 48);
    {
        let look = "the game's";
        let mut r = with_colours();
        let red = coloured_square(&mut r, "red", 50.0);
        let blue = coloured_square(&mut r, "blue", 50.0);
        let pixel = |d: &Drawn| {
            let (px, py) = pixel_of([0.0, 0.0, 6.0], w, h);
            d.rgb(px, py)
        };
        // A step of red, then a step of blue trailing over it: half of each.
        let mut before = frame(vec![model(1, &red, at(0.0, 0.0, 6.0))]);
        before.clock.step = 10;
        draw(&mut r, &before, None, w, h, SRGB);
        let mut now = frame(vec![model(1, &blue, at(0.0, 0.0, 6.0))]);
        now.clock.step = 11;
        now.feedback = Some(engine::scene::Feedback::default());
        let plain = pixel(&draw(&mut r, &now, None, w, h, SRGB));
        assert!(plain[0] > 100.0 && plain[2] > 100.0, "{look:?}: half red over half blue: {plain:?}");
        // The same two steps with the last step's fade taken off the picture laid: the red that comes through is less.
        let mut r = with_colours();
        let _red = coloured_square(&mut r, "red", 50.0);
        let blue = coloured_square(&mut r, "blue", 50.0);
        draw(&mut r, &before, None, w, h, SRGB);
        let mut darkened = frame(vec![model(1, &blue, at(0.0, 0.0, 6.0))]);
        darkened.clock.step = 11;
        darkened.feedback = Some(engine::scene::Feedback { darkened: 96, ..Default::default() });
        let less = pixel(&draw(&mut r, &darkened, None, w, h, SRGB));
        assert!(less[0] < plain[0], "{look:?}: the fade off the laid picture: {less:?} under {plain:?}");
        assert!((less[2] - plain[2]).abs() < 8.0, "{look:?}: the blue of this step as it was: {less:?}");
        // Blacks raised to the floor: a pixel with nothing on it takes the floor's grey in each channel; a floor above
        // a channel raises that one only.
        let mut r = with_colours();
        let red = coloured_square(&mut r, "red", 50.0);
        let mut first = frame(vec![model(1, &red, at(0.0, 0.0, 6.0))]);
        first.clock.step = 30;
        draw(&mut r, &first, None, w, h, SRGB);
        let mut floored = frame(vec![model(1, &red, at(0.0, 0.0, 6.0))]);
        floored.clock.step = 31;
        floored.feedback = Some(engine::scene::Feedback { floor: 96, ..Default::default() });
        let d = draw(&mut r, &floored, None, w, h, SRGB);
        let p = pixel(&d);
        let top_left = d.rgb(0, 0);
        assert!(p[0] > 200.0 && p[1] > 60.0 && p[2] > 60.0, "{look:?}: red with the floor's grey in the others: {p:?}");
        assert!(top_left[0] > 60.0 && top_left[1] > 60.0, "{look:?}: black raised to the floor: {top_left:?}");
    }
}

/// The game's kept picture (`Frame::kept`): a step's 3D picture kept, then laid over a later step's at the game's level
/// of 128: all of the kept picture at 128, half of each at 64, this step's own at 0 and on a step that does not ask.
#[test]
fn a_kept_picture_dissolves_into_the_later_steps() {
    use engine::scene::Kept;
    let (w, h) = (64, 48);
    let mut r = with_colours();
    let red = coloured_square(&mut r, "red", 50.0);
    let blue = coloured_square(&mut r, "blue", 50.0);
    let pixel = |d: &Drawn| {
        let (px, py) = pixel_of([0.0, 0.0, 6.0], w, h);
        d.rgb(px, py)
    };
    let mut kept = frame(vec![model(1, &red, at(0.0, 0.0, 6.0))]);
    kept.clock.step = 10;
    kept.kept = Some(Kept::Keep);
    let red_alone = pixel(&draw(&mut r, &kept, None, w, h, SRGB));
    let mut later = frame(vec![model(1, &blue, at(0.0, 0.0, 6.0))]);
    later.clock.step = 11;
    let blue_alone = pixel(&draw(&mut r, &later, None, w, h, SRGB));
    later.kept = Some(Kept::Lay { level: 128 });
    assert_eq!(pixel(&draw(&mut r, &later, None, w, h, SRGB)), red_alone, "the kept picture alone at 128");
    later.kept = Some(Kept::Lay { level: 64 });
    let half = pixel(&draw(&mut r, &later, None, w, h, SRGB));
    assert!(half[0] > 100.0 && half[2] > 100.0 && half[0] < red_alone[0], "half of each at 64: {half:?}");
    later.kept = Some(Kept::Lay { level: 0 });
    assert_eq!(pixel(&draw(&mut r, &later, None, w, h, SRGB)), blue_alone, "this step's own at 0");
}

/// The kept picture goes on dissolving through a change of the picture's size (a window resized, Cmd+F) in the middle
/// of it: laid on the game's screen where it now stands in the picture, as large as it now is.
#[test]
fn a_kept_picture_dissolves_on_through_a_change_of_size() {
    use engine::scene::Kept;
    let mut r = with_colours();
    let red = coloured_square(&mut r, "red", 0.5);
    let blue = coloured_square(&mut r, "blue", 50.0);
    let mut kept = frame(vec![model(1, &red, at(0.0, 0.0, 6.0))]);
    kept.clock.step = 10;
    kept.kept = Some(Kept::Keep);
    let first = draw(&mut r, &kept, None, 64, 48, SRGB);
    let red_alone = first.rgb(32, 24);
    assert!(red_alone[0] > 200.0 && red_alone[2] < 50.0, "the red square kept: {red_alone:?}");
    let mut later = frame(vec![model(1, &blue, at(0.0, 0.0, 6.0))]);
    later.kept = Some(Kept::Lay { level: 128 });
    // Twice the size (the window to a full screen of the same shape), then wider (the game's screen in its middle with
    // bars beside it), then back.
    for (step, [w, h]) in [(11u64, [128u32, 96u32]), (12, [96, 48]), (13, [64, 48])] {
        later.clock.step = step;
        let d = draw(&mut r, &later, None, w, h, SRGB);
        d.save(&format!("kept-resized-{w}x{h}"));
        assert_eq!(d.rgb(w / 2, h / 2), red_alone, "{w} x {h}: the kept red square in the middle, laid alone at 128");
        let edge = d.rgb(w / 2 - h / 4, h / 2);
        assert!(edge[2] < 50.0, "{w} x {h}: the kept picture beside the square, not this step's blue: {edge:?}");
    }
}

/// The trail goes by the game's steps, not by the pictures drawn: at Frame Rate 30 a scene runs two steps at a callback
/// and draws only the second, and the step not drawn (handed over all the same: `ask`) lays the trail's held picture
/// as a drawn one does. Where the step not drawn would have shown what the drawn one shows, the picture after it is the
/// one a screen drawing every step shows.
#[test]
fn the_trail_goes_by_the_steps_not_the_pictures() {
    use engine::scene::Feedback;
    let (w, h) = (64, 48);
    // A red square, then steps of nothing but the sky's black trailing it: half of it a step.
    let trailed = |every: bool| {
        let mut r = with_colours();
        let red = coloured_square(&mut r, "red", 50.0);
        let mut first = frame(vec![model(1, &red, at(0.0, 0.0, 6.0))]);
        first.clock.step = 10;
        first.feedback = Some(Feedback::default());
        r.ask(&first);
        let mut last = draw(&mut r, &first, None, w, h, SRGB);
        let mut next = frame(vec![]);
        next.feedback = Some(Feedback::default());
        for step in 11..=14 {
            next.clock.step = step;
            r.ask(&next);
            if every || step % 2 == 0 {
                last = draw(&mut r, &next, None, w, h, SRGB);
            }
        }
        last
    };
    let (px, py) = pixel_of([0.0, 0.0, 6.0], w, h);
    let (each, pairs) = (trailed(true), trailed(false));
    assert!(each.rgb(px, py)[0] > 0.0, "the trail still there after four steps: {:?}", each.rgb(px, py));
    assert_eq!(pairs.rgb(px, py), each.rgb(px, py), "the trail after four steps, two drawn");
    assert_eq!(pairs.bytes, each.bytes);
}

/// The motion blur's darkening goes by the game's steps too (`the_trail_goes_by_the_steps_not_the_pictures`):
/// the loading screen darkens its held picture on every second step, and at Frame Rate 30 the steps drawn are those
/// that do not darken; the picture after five such pairs is the one a screen drawing every step shows.
#[test]
fn the_blur_darkens_by_the_steps_not_the_pictures() {
    use engine::scene::Blur;
    let (w, h) = (64, 48);
    let (px, py) = pixel_of([0.0, 0.0, 6.0], w, h);
    // A white square, then a load darkening on every second step (the loading screen's): the drawn steps are those
    // that do not darken.
    let blurred = |every: bool| {
        let mut r = with_colours();
        let white = coloured_square(&mut r, "white", 0.5);
        let mut shown = frame(vec![model(1, &white, at(0.0, 0.0, 6.0))]);
        shown.clock.step = 10;
        r.ask(&shown);
        let mut last = draw(&mut r, &shown, None, w, h, SRGB);
        let mut held = Frame::default();
        for step in 11..=20 {
            held.clock.step = step;
            held.blur = Some(Blur { level: if step % 2 == 1 { 127 } else { 128 } });
            r.ask(&held);
            if every || step % 2 == 0 {
                last = draw(&mut r, &held, None, w, h, SRGB);
            }
        }
        last
    };
    let (each, pairs) = (blurred(true), blurred(false));
    assert!(each.rgb(px, py)[0] < 255.0, "five darkenings: {:?}", each.rgb(px, py));
    assert_eq!(pairs.rgb(px, py), each.rgb(px, py), "five darkenings, the darkening steps not drawn");
    assert_eq!(pairs.bytes, each.bytes);
}

/// The game's motion blur (`Frame::blur`): the whole picture last shown, its 2D too, drawn again behind what the step
/// draws, once a game step, in the game's colour for it: at 128 it stays (on the console's 5 bits, as Version 1's Full
/// Color draws it back), at 127 every colour goes one of its 31 steps down, so white is black after 31 and not before.
/// A pixel the held picture left black shows what is behind it; a step that does not ask draws no held picture.
#[test]
fn the_game_holds_its_last_picture_across_a_load() {
    use engine::scene::Blur;
    let (w, h) = (64, 48);
    let mut r = with_colours();
    let white = coloured_square(&mut r, "white", 0.5);
    let (mx, my) = pixel_of([0.0, 0.0, 6.0], w, h);
    // One of the 31 steps in the picture's bytes.
    let steps = |k: f32| [k * 255.0 / 31.0; 3];
    // The picture shown: a white square in the middle, and in the 2D a grey between two steps at the top left.
    let mut canvas = Canvas::new(Screen { width: 320, height: 224 });
    canvas.add(fill(0, Blend::Opaque, rect(0, 0, 40, 40), Rgb { r: 100, g: 100, b: 100 }));
    let mut shown = frame(vec![model(1, &white, at(0.0, 0.0, 6.0))]);
    shown.clock.step = 10;
    let d = draw(&mut r, &shown, Some(&canvas), w, h, SRGB);
    assert_eq!(d.rgb(mx, my), [255.0; 3]);
    assert!(close(d.rgb(2, 2), [100.0; 3], 1.0), "{:?}", d.rgb(2, 2));
    // The load's first step: nothing of its own, the last picture as it is. The white stays; the grey takes the
    // console's own value, its 5 bits (100 of 255 is 12 steps and a part).
    let empty = Canvas::new(Screen { width: 320, height: 224 });
    let mut held = Frame { blur: Some(Blur { level: 128 }), ..Frame::default() };
    held.clock.step = 11;
    let first = draw(&mut r, &held, Some(&empty), w, h, SRGB);
    first.save("blur");
    assert_eq!(first.rgb(mx, my), [255.0; 3], "the 3D of the last picture");
    assert!(close(first.rgb(2, 2), steps(12.0), 1.0), "its 2D too, on its 5 bits: {:?}", first.rgb(2, 2));
    assert_eq!(first.rgb(w - 2, h - 2), BLACK, "black where it was black");
    // A later frame of the same step draws the same held picture; the next step at 128 holds it as it is.
    let again = draw(&mut r, &held, Some(&empty), w, h, SRGB);
    assert_eq!(again.bytes, first.bytes, "the same step's frames draw the same picture");
    held.clock.step = 12;
    assert_eq!(draw(&mut r, &held, Some(&empty), w, h, SRGB).bytes, first.bytes, "as it is at 128");
    // The game's darker colour: a step down each time, black after 31 and not before.
    held.blur = Some(Blur { level: 127 });
    for darkening in 1..=31 {
        held.clock.step += 1;
        let d = draw(&mut r, &held, Some(&empty), w, h, SRGB);
        let left = 31.0 - darkening as f32;
        assert!(close(d.rgb(mx, my), steps(left), 1.0), "darkening {darkening}: {:?}", d.rgb(mx, my));
        assert!(close(d.rgb(2, 2), steps((12.0 - darkening as f32).max(0.0)), 1.0), "darkening {darkening}: {:?}", d.rgb(2, 2));
    }
    // What a step draws is in front of the held picture; a black pixel of it shows what is behind (the sky).
    let mut r = with_colours();
    let white = coloured_square(&mut r, "white", 0.5);
    let blue = coloured_square(&mut r, "blue", 0.03);
    let mut shown = frame(vec![model(1, &white, at(0.0, 0.0, 6.0))]);
    shown.clock.step = 10;
    draw(&mut r, &shown, None, w, h, SRGB);
    let mut over = frame(vec![model(2, &blue, at(0.0, 0.0, 0.9))]);
    over.clock.step = 11;
    over.blur = Some(Blur { level: 128 });
    over.environment.fog = street_fog();
    let d = draw(&mut r, &over, None, w, h, SRGB);
    d.save("blur-behind");
    assert_eq!(d.rgb(mx, my), BLUE, "this step's in front");
    let beside = pixel_of([0.35, 0.0, 6.0], w, h);
    assert_eq!(d.rgb(beside.0, beside.1), [255.0; 3], "the held picture behind it");
    let sky = d.rgb(2, 2);
    assert!(sky[0] > 90.0 && sky[2] > 100.0, "the sky where the held picture is black: {sky:?}");
    // The same behind a step that draws an averaged see-through shape (the pass that gathers them).
    add_picture(&mut r, "pictures3d/bright", &see_through(255, 255, 255));
    add_mesh(&mut r, "meshes/pane", &mesh(&[square(facing(0.0, 0.0, 0.0, 0.03), 0)], vec![material("pictures3d/bright", Blend::Average, true)], 128));
    over.models.push(model(3, "meshes/pane", at(-0.3, -0.3, 0.9)));
    over.clock.step = 12;
    let d = draw(&mut r, &over, None, w, h, SRGB);
    assert_eq!((d.rgb(mx, my), d.rgb(beside.0, beside.1)), (BLUE, [255.0; 3]), "with averaged shapes in the step");
    // A step that does not ask: its own picture alone.
    let mut plain = frame(vec![]);
    plain.clock.step = 13;
    let d = draw(&mut r, &plain, None, w, h, SRGB);
    assert_eq!(d.rgb(beside.0, beside.1), BLACK, "no held picture where none is asked");
    // The window resized as a load begins, and again within its step: the picture last shown is held at the size it
    // was drawn at and laid over the whole new picture.
    let mut shown = frame(vec![model(1, &white, at(0.0, 0.0, 6.0))]);
    shown.clock.step = 20;
    draw(&mut r, &shown, None, w, h, SRGB);
    let mut held = Frame { blur: Some(Blur { level: 128 }), ..Frame::default() };
    held.clock.step = 21;
    for (w2, h2) in [(2 * w, 2 * h), (3 * w, 3 * h)] {
        let d = draw(&mut r, &held, None, w2, h2, SRGB);
        let (cx, cy) = pixel_of([0.0, 0.0, 6.0], w2, h2);
        assert_eq!(d.rgb(cx, cy), [255.0; 3], "the last picture held across the resize to {w2}x{h2}");
        assert_eq!(d.rgb(2, 2), BLACK, "black where it was black");
    }
}

/// The held picture with the base carried smooth (`Picture::smooth`; docs/notes/fade-smooth.md): a door's fade goes down
/// from the picture shown. At 128 it is that picture, a floor's slope into the fog with its fractions; the game's darker
/// colour takes one of the console's steps off each colour (8 of the game's values: 8 or 9 of the screen's bytes on
/// Version 1's line), its fractions kept, never cut to the 5 bits; black after as many darkenings as the console's
/// picture takes, 31 for the game's white. With the base not smooth, as before (the test above).
#[test]
fn a_held_picture_keeps_the_smooth_base() {
    use engine::scene::Blur;
    use gpu::picture::Picture;
    let mut r = with_colours();
    r.set_picture(Picture { smooth: true, ..Picture::PLAIN });
    r.set_black_level(gpu::BlackLevel::OFF);
    add_picture(&mut r, "pictures3d/white-marked", &see_through(255, 255, 255));
    let mut m = square_mesh("white-marked", [[-2.0, 0.5, 4.5], [2.0, 0.5, 4.5], [-2.0, 0.5, 1.0], [2.0, 0.5, 1.0]], [0.0, -1.0, 0.0]);
    m.materials[0].dither = true;
    add_mesh(&mut r, "meshes/floor", &m);
    let mut shown = frame(vec![model(1, "meshes/floor", at(0.0, 0.0, 0.0))]);
    shown.environment.fog = street_fog();
    shown.clock.step = 10;
    let (w, h) = (128, 96);
    let bytes = |d: &Drawn, y: u32| d.rgb(w / 2, y).map(|l| encode(l) * 255.0);
    // How many of the floor's pixels down the middle lie between two of the screen's bytes.
    let between = |d: &Drawn| (h / 2..h).filter(|&y| bytes(d, y).iter().any(|&b| (b - b.round()).abs() > 0.15)).count();
    let seen = draw(&mut r, &shown, None, w, h, FLOAT);
    assert!(between(&seen) > (h / 2) as usize / 2, "the slope smooth as shown: {} of {}", between(&seen), h / 2);
    let mut held = Frame { blur: Some(Blur { level: 128 }), ..Frame::default() };
    held.clock.step = 11;
    let first = draw(&mut r, &held, None, w, h, FLOAT);
    first.save("blur-smooth");
    for y in h / 2..h {
        assert!(close(bytes(&first, y), bytes(&seen, y), 0.25), "at 128 the picture shown, row {y}: {:?} {:?}", bytes(&first, y), bytes(&seen, y));
    }
    held.blur = Some(Blur { level: 127 });
    held.clock.step = 12;
    let darker = draw(&mut r, &held, None, w, h, FLOAT);
    for y in h / 2..h {
        let (a, b) = (bytes(&first, y), bytes(&darker, y));
        for k in 0..3 {
            if a[k] > 10.0 {
                assert!((7.7..=9.3).contains(&(a[k] - b[k])), "one step down, row {y}: {a:?} to {b:?}");
            }
        }
    }
    assert!(between(&darker) > (h / 2) as usize / 2, "its fractions kept: {} of {}", between(&darker), h / 2);
    // Not black while the brightest colour has steps left (a step shows as 9 of the screen's bytes at most), black
    // after the 31st darkening.
    let most = (h / 2..h).map(|y| bytes(&seen, y).into_iter().fold(0.0, f32::max)).fold(0.0, f32::max);
    for darkening in 2..=31 {
        held.clock.step += 1;
        let d = draw(&mut r, &held, None, w, h, FLOAT);
        let left = (h / 2..h).filter(|&y| bytes(&d, y).iter().any(|&b| b > 0.5)).count();
        if (darkening as f32) < most / 9.0 {
            assert!(left > 0, "darkening {darkening}: black before its steps ran out ({most})");
        }
        if darkening == 31 {
            assert_eq!(left, 0, "black after the 31st darkening");
        }
    }
}

/// An effect with a depth rule takes its band's picture and its band's size (lines of the logical screen at its depth),
/// as the game's snow and rain do: 4 lines at 2 m are 3.6 cm, whatever the size it was handed with.
#[test]
fn an_effect_takes_its_depth_bands_picture_and_size() {
    let mut r = with_colours();
    let places = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    let band = |from: f32, lines: f32, picture: &str| engine::scene::Band { from, picture: PictureName::new(picture), lines, places: None };
    let bands = engine::scene::DepthBands { bands: vec![band(0.0, 4.0, "pictures3d/green"), band(8.0, 1.0, "pictures3d/blue")] };
    let mut item = plain_item(Shape::Sprite { place: [0.0, 0.0, 2.0], size: [0.2, 0.2], places, from_corner: false });
    item.picture = PictureName::new("pictures3d/red");
    item.bands = Some(bands);
    let (w, h) = (640, 480);
    let mut f = frame(vec![]);
    f.items = vec![item.clone()];
    let d = draw(&mut r, &f, None, w, h, SRGB);
    let p = |x: f32| {
        let (px, py) = pixel_of([x, 0.0, 2.0], w, h);
        d.rgb(px, py)
    };
    assert_eq!((p(-0.012), p(0.012)), (GREEN, GREEN), "the near band's picture, 1.8 cm to each side");
    assert_eq!((p(-0.03), p(0.03)), (BLACK, BLACK), "its band's size, not the 20 cm it was handed with");
    // At 40 m: the far band, a line (17.9 cm there).
    item.shape = Shape::Sprite { place: [0.0, 0.0, 40.0], size: [0.2, 0.2], places, from_corner: false };
    f.items = vec![item];
    let d = draw(&mut r, &f, None, w, h, SRGB);
    let (px, py) = pixel_of([0.0, 0.0, 40.0], w, h);
    assert_eq!(d.rgb(px, py), BLUE, "the far band's picture");
}

// ---- Records from files, each once ----

#[test]
fn records_are_read_once_and_put_on_the_card_once() {
    let dir = std::env::temp_dir().join(format!("engine-gpu-records-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut m = mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/red", Blend::Opaque, false)], 128);
    engine::named::write_record(&dir, "wall", &mut m).unwrap();
    let mut p = solid(255, 0, 0);
    engine::named::write_record(&dir, "red", &mut p).unwrap();
    let mut r = renderer_reading(Some(&dir));
    let f = frame(vec![model(1, "meshes/wall", at(0.0, 0.0, 5.0))]);
    let first = draw(&mut r, &f, None, 32, 24, SRGB);
    assert_eq!((first.rgb(16, 12), r.stats().left_out), (BLACK, 1), "not in yet: left out, never waited for");
    assert!(r.wait_for_records(Duration::from_secs(10)), "the mesh came in");
    let _ = draw(&mut r, &f, None, 32, 24, SRGB);
    assert!(r.wait_for_records(Duration::from_secs(10)), "its picture came in");
    let uploads = r.resources.uploads();
    for _ in 0..5 {
        let d = draw(&mut r, &f, None, 32, 24, SRGB);
        assert_eq!(d.rgb(16, 12), RED);
    }
    assert_eq!(r.resources.uploads(), uploads, "nothing put on the card again");
    // A record that is not there is asked for once and left out.
    let missing = frame(vec![model(2, "meshes/none", at(0.0, 0.0, 5.0))]);
    let _ = draw(&mut r, &missing, None, 32, 24, SRGB);
    assert!(r.wait_for_records(Duration::from_secs(10)));
    let _ = draw(&mut r, &missing, None, 32, 24, SRGB);
    assert_eq!(r.stats().left_out, 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_record_read_where_the_game_reads_its_file_is_drawn_at_the_first_picture() {
    use engine::loads::Drawing as _;
    let dir = std::env::temp_dir().join(format!("engine-gpu-ahead-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut m = mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/red", Blend::Opaque, false)], 128);
    engine::named::write_record(&dir, "wall", &mut m).unwrap();
    let mut p = solid(255, 0, 0);
    engine::named::write_record(&dir, "red", &mut p).unwrap();
    let mut r = renderer_reading(Some(&dir));
    // As the game's loads ask it: the mesh alone; its picture comes with it, and the step's end waits for both.
    let reader = r.resources.reader().expect("a records folder");
    reader.ask("meshes/wall");
    reader.ask("meshes/wall");
    reader.ask("files/not-drawn");
    assert_eq!(reader.settle(Duration::from_secs(10)), 1, "the mesh asked once, the other kind not the drawing's");
    assert_eq!(reader.settle(Duration::from_secs(10)), 0, "nothing out");
    let f = frame(vec![model(1, "meshes/wall", at(0.0, 0.0, 5.0))]);
    let d = draw(&mut r, &f, None, 32, 24, SRGB);
    assert_eq!((d.rgb(16, 12), r.stats().left_out), (RED, 0), "drawn whole at the first picture that names it");
    // A thing the drawing names that no load read is left out until in, and the loads' wait never waits for it.
    let f = frame(vec![model(2, "meshes/floor", at(0.0, 0.0, 5.0))]);
    let mut m = mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/red", Blend::Opaque, false)], 128);
    engine::named::write_record(&dir, "floor", &mut m).unwrap();
    draw(&mut r, &f, None, 32, 24, SRGB);
    assert_eq!(r.stats().left_out, 1, "left out of the picture that first names it");
    assert_eq!(reader.settle(Duration::from_secs(10)), 0, "the drawing's own ask is not the loads'");
    assert!(r.resources.wait(Duration::from_secs(10)), "a check's run waits for it after the picture");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A finer picture handed in (SH Studio's Clear Textures page): the colour row it is handed in for is drawn from it,
/// each finer texel at its place in the game's texels (detail 2: the wall's left quarter takes the finer picture's own
/// first column); not shown, taken away, or handed in for another row: the game's own picture, unchanged.
#[test]
fn a_finer_picture_handed_in_is_drawn_in_its_rows_place() {
    let dir = std::env::temp_dir().join(format!("engine-gpu-finer-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let wall = Square { texels: [2.0, 1.0], ..square(facing(0.0, 0.0, 0.0, 2.5), 0) };
    let mut m = mesh(&[wall], vec![material("pictures3d/two", Blend::Opaque, false)], 128);
    engine::named::write_record(&dir, "wall", &mut m).unwrap();
    let mut p = picture(2, 1, &[[255, 0, 0, draw2d::Texel::SOLID], [0, 0, 255, draw2d::Texel::SOLID]]);
    engine::named::write_record(&dir, "two", &mut p).unwrap();
    // The finer picture: 2 x 2 to each texel, its first column green, then red, then blue.
    let row = [[0u8, 255, 0, draw2d::Texel::SOLID], [255, 0, 0, draw2d::Texel::SOLID], [0, 0, 255, draw2d::Texel::SOLID], [0, 0, 255, draw2d::Texel::SOLID]];
    let fine = picture(4, 2, &[row, row].concat());

    let mut r = renderer_reading(Some(&dir));
    let f = frame(vec![model(1, "meshes/wall", at(0.0, 0.0, 5.0))]);
    // Each colour's pixels along the middle row: green, red, blue.
    let mut count = |r: &mut Renderer| {
        for _ in 0..2 {
            let _ = draw(r, &f, None, 32, 24, SRGB);
            assert!(r.wait_for_records(Duration::from_secs(10)));
        }
        let d = draw(r, &f, None, 32, 24, SRGB);
        let mut n = [0; 3];
        for x in 0..32 {
            let c = d.rgb(x, 12);
            if c[1] > 200.0 && c[0] < 50.0 {
                n[0] += 1;
            } else if c[0] > 200.0 && c[1] < 50.0 {
                n[1] += 1;
            } else if c[2] > 200.0 && c[0] < 50.0 {
                n[2] += 1;
            }
        }
        n
    };
    let own = count(&mut r);
    assert!(own[0] == 0 && own[1] > 4 && own[2] > 4, "the game's picture: red and blue {own:?}");
    r.set_finer_picture("pictures3d/two", 1, Some((&fine, 2)));
    assert_eq!(count(&mut r), own, "handed in for another colour row: the game's picture");
    r.set_finer_picture("pictures3d/two", 1, None);
    r.set_finer_picture("pictures3d/two", 0, Some((&fine, 2)));
    let finer = count(&mut r);
    assert!(finer[0] > 2 && finer[1] > 2 && finer[0] + finer[1] == own[1] && finer[2] == own[2], "the finer picture: its green quarter {finer:?} of {own:?}");
    r.show_finer(false);
    assert_eq!(count(&mut r), own, "not shown: the game's picture, the finer one kept aside");
    r.show_finer(true);
    assert_eq!(count(&mut r), finer, "shown again at once");
    r.set_finer_picture("pictures3d/two", 0, None);
    assert_eq!(count(&mut r), own, "taken away: the game's picture");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- The 2D canvas ----

fn fill(layer: u16, blend: Blend, rect: draw2d::Rect, rgb: Rgb) -> Draw {
    Draw { layer, blend, dither: false, kind: DrawKind(0), shape: draw2d::Shape::Fill { rect, rgb } }
}

fn rect(x: i32, y: i32, width: i32, height: i32) -> draw2d::Rect {
    draw2d::Rect { x, y, width, height }
}

#[test]
fn the_2d_canvas_is_drawn_last_over_the_scene() {
    let mut r = with_colours();
    let wall = coloured_square(&mut r, "red", 50.0);
    let f = frame(vec![model(1, &wall, at(0.0, 0.0, 5.0))]);
    let mut canvas = Canvas::new(Screen { width: 320, height: 224 });
    // Back (layer 5): green on the left half. Front (layer 1): blue on the top left quarter, added after a draw in
    // front of it, so the order is the canvas's layers, not the order added.
    canvas.add(fill(1, Blend::Opaque, rect(0, 0, 80, 56), Rgb { r: 0, g: 0, b: 255 }));
    canvas.add(fill(5, Blend::Opaque, rect(0, 0, 160, 224), Rgb { r: 0, g: 255, b: 0 }));
    // Averaged white over the right half's bottom.
    canvas.add(fill(3, Blend::Average, rect(160, 112, 160, 112), Rgb { r: 255, g: 255, b: 255 }));
    let (w, h) = (64, 48);
    let d = draw(&mut r, &f, Some(&canvas), w, h, SRGB);
    d.save("canvas");
    assert_eq!(d.rgb(4, 4), BLUE, "the front layer");
    assert_eq!(d.rgb(4, 40), GREEN, "the back layer over the scene");
    assert_eq!(d.rgb(60, 4), RED, "the scene where the canvas draws nothing");
    // Red and white averaged on the game's values, as the game's 2D is: half of (white less 4, plus the red's).
    assert_eq!(d.rgb(60, 40), [byte(246.0), byte(122.0), byte(122.0)]);
    // A wide output: the canvas fills the 4:3 middle only, as the scene does, with bars beside it.
    let mut whole = Canvas::new(Screen { width: 640, height: 448 });
    whole.add(fill(0, Blend::Opaque, rect(0, 0, 640, 448), Rgb { r: 0, g: 0, b: 255 }));
    let d = draw(&mut r, &f, Some(&whole), 160, 90, SRGB);
    assert_eq!((d.rgb(10, 45), d.rgb(80, 45), d.rgb(150, 45)), (BLACK, BLUE, BLACK));
}

#[test]
fn the_canvas_draws_the_games_pictures_with_their_texels() {
    let mut r = with_colours();
    let mut textures = Textures::new();
    // A 2x1 picture: solid white, then see-through white.
    let tex = textures.add(draw2d::Picture {
        width: 2,
        height: 1,
        texels: vec![[255, 255, 255, draw2d::Texel::SOLID], [255, 255, 255, draw2d::Texel::SEE_THROUGH]],
    });
    r.sync_textures(&mut textures);
    let uploads = r.resources.uploads();
    r.sync_textures(&mut textures);
    assert_eq!(r.resources.uploads(), uploads, "a picture put on the card once");
    let wall = coloured_square(&mut r, "red", 50.0);
    let f = frame(vec![model(1, &wall, at(0.0, 0.0, 5.0))]);
    let mut canvas = Canvas::new(Screen { width: 320, height: 224 });
    let p = |x, y| draw2d::Point { x, y };
    let shape = draw2d::Shape::Picture {
        tex,
        src: rect(0, 0, 2, 1),
        dst: [p(0, 0), p(320, 0), p(0, 224), p(320, 224)],
        tint: Tint { r: 0.5, g: 1.0, b: 1.0 },
    };
    canvas.add(Draw { layer: 0, blend: Blend::Subtract, dither: false, kind: DrawKind(0), shape });
    let (w, h) = (64, 48);
    let d = draw(&mut r, &f, Some(&canvas), w, h, FLOAT);
    d.save("canvas-picture");
    // Left: the solid texel tinted (red at half: 124), not dithered: its 5 bits, 120.
    assert!(is_exactly(d.rgb(10, 24), [120.0, 248.0, 248.0]), "{:?}", d.rgb(10, 24));
    // Right: the see-through texel subtracted from the red scene on the game's colour values, as the game's 2D is
    // (below black cut by the final pass).
    assert!(is_exactly(d.rgb(54, 24), [128.0, 0.0, 0.0]), "{:?}", d.rgb(54, 24));
}

// ---- Blending the last two steps, and the card's times ----

#[test]
fn the_last_two_steps_are_blended_for_the_show_time() {
    let mut r = with_colours();
    let dot = coloured_square(&mut r, "red", 0.2);
    let mut frames = Frames::new();
    frames.hand_over(&mut frame(vec![model(1, &dot, at(-1.0, 0.0, 4.0))]));
    frames.hand_over(&mut frame(vec![model(1, &dot, at(1.0, 0.0, 4.0))]));
    let out = Offscreen::new(r.gpu(), 64, 48, SRGB);
    r.draw_frames(&frames, 0.5, None, &out.output());
    let d = Drawn { bytes: out.read(r.gpu()), width: 64, height: 48, format: SRGB };
    assert_eq!(d.rgb(32, 24), RED, "halfway between the two steps");
}

#[test]
fn the_card_times_each_pass() {
    let mut r = with_colours();
    r.time_passes();
    let wall = coloured_square(&mut r, "red", 50.0);
    let f = frame(vec![model(1, &wall, at(0.0, 0.0, 5.0))]);
    let mut canvas = Canvas::new(Screen { width: 320, height: 224 });
    canvas.add(fill(0, Blend::Opaque, rect(0, 0, 10, 10), Rgb { r: 0, g: 0, b: 255 }));
    let out = Offscreen::new(r.gpu(), 64, 48, SRGB);
    let mut seen = Vec::new();
    for _ in 0..12 {
        r.draw(&f, Some(&canvas), &out.output());
        r.gpu().wait();
        seen.push(r.pass_times());
    }
    assert_eq!(r.stats().passes, 3, "the scene, the grade (the canvas over it) and the final pass: {:?}", r.stats());
    if !r.times_passes() {
        assert!(!r.gpu().timestamps, "the card has timestamps, but the timer could not start (see the error stream)");
        eprintln!("THIS CARD CANNOT TIME PASSES (no timestamp queries): pass times are not measured on it.");
        assert!(seen.iter().all(Option::is_none));
        return;
    }
    // From the third frame on, each frame has a frame's times read back (two frames behind, never waited for).
    for times in &seen[2..] {
        let times = times.expect("times read back within two frames");
        assert!(times.scene > 0.0 && times.grade > 0.0 && times.last > 0.0, "every pass drawn timed: {times:?}");
        assert!(times.blend == 0.0, "no averaged texels: no blend pass: {times:?}");
        assert!(times.shown == 0.0, "the canvas draws: the grade and the final pass apart: {times:?}");
        assert!(times.total() < 100.0, "{times:?}");
    }
    // Nothing of the 2D drawn: the grade and the final pass as one, timed in its own row.
    let mut seen = Vec::new();
    for _ in 0..4 {
        r.draw(&f, None, &out.output());
        r.gpu().wait();
        seen.push(r.pass_times());
    }
    assert_eq!(r.stats().passes, 2, "the scene and the shown pass: {:?}", r.stats());
    let times = seen.last().unwrap().expect("times read back within two frames");
    assert!(times.shown > 0.0 && times.grade == 0.0 && times.last == 0.0, "the shown pass timed alone: {times:?}");
    eprintln!("pass times on {}: {:?}", r.gpu().name, seen.last().unwrap());
}

// ---- The game's light and fog ----

/// A square of one colour facing `normal`, its corners as given, every corner shade 128, its bounds kept.
fn lit_square(r: &mut Renderer, name: &str, colour: &str, corners: [[f32; 3]; 4], normal: [f32; 3]) -> String {
    let m = square_mesh(colour, corners, normal);
    let name = format!("meshes/{name}");
    add_mesh(r, &name, &m);
    name
}

/// A lit square is laid out as the game lays out its rooms: in pieces of half a metre at most, so its light, worked out
/// at their corners (scene.wgsl `game_shade`), follows the light as a room's does.
fn square_mesh(colour: &str, corners: [[f32; 3]; 4], normal: [f32; 3]) -> Mesh {
    let lerp = |a: [f32; 3], b: [f32; 3], t: f32| std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t);
    let across = |a: [f32; 3], b: [f32; 3]| ((0..3).map(|k| (b[k] - a[k]).powi(2)).sum::<f32>().sqrt() / 0.5).ceil().max(1.0) as usize;
    let (nu, nv) = (across(corners[0], corners[1]), across(corners[0], corners[2]));
    let at = |u: usize, v: usize| {
        let (tu, tv) = (u as f32 / nu as f32, v as f32 / nv as f32);
        lerp(lerp(corners[0], corners[1], tu), lerp(corners[2], corners[3], tu), tv)
    };
    let pieces: Vec<Square> = (0..nv).flat_map(|v| (0..nu).map(move |u| (u, v))).map(|(u, v)| square([at(u, v), at(u + 1, v), at(u, v + 1), at(u + 1, v + 1)], 0)).collect();
    let mut m = mesh(&pieces, vec![material(&format!("pictures3d/{colour}"), Blend::Opaque, false)], 128);
    m.normals = normal.repeat(4 * pieces.len());
    let lo: [f32; 3] = std::array::from_fn(|k| corners.iter().map(|c| c[k]).fold(f32::INFINITY, f32::min));
    let hi: [f32; 3] = std::array::from_fn(|k| corners.iter().map(|c| c[k]).fold(f32::NEG_INFINITY, f32::max));
    m.bounds = [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]];
    m
}

/// The first street's fog colour, with a ramp from nothing at 1 m to all at 4 m (an eighth of a metre a step) and all
/// fog on to its end at 5 m.
fn street_fog() -> Fog {
    let ramp = (0..40).map(|i| ((i as f32 - 8.0) / 24.0).clamp(0.0, 1.0)).collect();
    Fog { on: true, near: 4.0, far: 5.0, colour: [108.0 / 255.0, 100.0 / 255.0, 116.0 / 255.0], ramp, step: 0.125, intensity: 0.0, focus: None }
}

/// Fog by view depth, as the game fogs a corner: nothing near, part way between (the corner's colour faded by the
/// ramp's entry, the fog's colour laid over a texel with the see-through mark by as much; one without the mark only
/// fades toward black), and a thing wholly in fog exactly the sky's colour (no band at the horizon); past the fog's end
/// nothing is drawn at all.
#[test]
fn the_fog_follows_the_games_ramp_and_meets_the_sky() {
    let mut r = with_colours();
    // The town's pictures carry the see-through mark, through which the game's fog lays its colour on.
    add_picture(&mut r, "pictures3d/white-marked", &see_through(255, 255, 255));
    let square_at = |r: &mut Renderer, name: &str| lit_square(r, name, "white-marked", facing(0.0, 0.0, 0.0, 0.3), [0.0, 0.0, -1.0]);
    let (near, mid, far, gone) = (square_at(&mut r, "a"), square_at(&mut r, "b"), square_at(&mut r, "c"), square_at(&mut r, "d"));
    // A texel without the mark covers the fog's colour: it only fades toward black.
    let unmarked = lit_square(&mut r, "e", "white", facing(0.0, 0.0, 0.0, 0.3), [0.0, 0.0, -1.0]);
    let (w, h) = (128, 96);
    let mut f = frame(vec![
        model(1, &near, at(-0.6, 0.0, 0.8)),
        model(2, &mid, at(0.0, 0.0, 2.5)),
        model(3, &far, at(2.0, 0.0, 4.5)),
        model(4, &gone, at(0.0, -0.8, 6.0)),
        model(5, &unmarked, at(0.0, 0.7, 2.5)),
    ]);
    f.environment.fog = street_fog();
    let d = draw(&mut r, &f, None, w, h, FLOAT);
    d.save("fog");
    let sky = d.rgb(2, 2);
    let fog = [108.0, 100.0, 116.0];
    assert!(close(sky, fog.map(|c| in_light(laid(c, true))), 1e-3), "the sky is the fog's colour, a shape the game dithers: {sky:?}");
    let p = |x, y, z| {
        let (px, py) = pixel_of([x, y, z], w, h);
        d.rgb(px, py)
    };
    assert!(close(p(-0.6, 0.0, 0.8), [1.0; 3], 2e-3), "no fog before a metre: {:?}", p(-0.6, 0.0, 0.8));
    // 2.5 m: step 20 of the ramp, 12 past its start of 8: half fog. The corner's colour 128 faded to 64, the white
    // texel times it 124; the fog's colour at half laid over, each a write of its own.
    let half: [f32; 3] = fog.map(|c| in_light(laid(124.0, false) + laid(c * 0.5, false)));
    assert!(close(p(0.0, 0.0, 2.5), half, 2e-3), "half fog at 2.5 m: {:?} {half:?}", p(0.0, 0.0, 2.5));
    assert!(close(p(0.0, 0.7, 2.5), [in_light(laid(124.0, false)); 3], 2e-3), "unmarked: faded only, no fog's colour: {:?}", p(0.0, 0.7, 2.5));
    assert_eq!(p(2.0, 0.0, 4.5), sky, "wholly fogged: exactly the sky");
    assert_eq!(r.stats().fogged_out, 1, "past the fog's end: not drawn");
}

/// A leaf quad (a lit item) in the fog, as the game draws a see-through shape: its texels written as they are, in the
/// colour the game hands (faded by the game once for its whole group, so the same at any depth), dithered; then the
/// fog's colour by the fog at the quad's own depth added as a write of its own, only on a texel without the see-through
/// mark; nothing past the fog's end.
#[test]
fn a_leaf_quad_takes_the_fogs_colour_as_a_second_write() {
    let mut r = with_colours();
    add_picture(&mut r, "pictures3d/white-marked", &see_through(255, 255, 255));
    let places = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    let leaf = |id: u64, x: f32, y: f32, z: f32, picture: &str| Item {
        id: Id(id),
        shape: Shape::Decal { corners: facing(x, y, z, 0.3), places },
        picture: PictureName::new(picture),
        colour: [0.5; 3],
        blend: Blend::Opaque,
        dither: true,
        mark: None,
        bands: None,
        lit: true,
        nearer: 0.0,
        ordered_at: None,
        ordered_nearer: None,
        layer: 0,
        cut: false,
        flame: false,
        light: None,
    };
    let (w, h) = (128, 96);
    let mut f = frame(Vec::new());
    f.items = vec![
        leaf(1, -0.6, 0.0, 0.8, "pictures3d/white"),
        leaf(2, 0.0, 0.0, 2.5, "pictures3d/white"),
        leaf(3, 0.0, 0.7, 2.5, "pictures3d/white-marked"),
        leaf(4, 0.0, -0.8, 6.0, "pictures3d/white"),
    ];
    f.environment.fog = street_fog();
    let d = draw(&mut r, &f, None, w, h, FLOAT);
    d.save("leaf-in-fog");
    let fog = [108.0, 100.0, 116.0];
    let p = |x, y, z| {
        let (px, py) = pixel_of([x, y, z], w, h);
        d.rgb(px, py)
    };
    // The handed colour 64 of 128 on the white texel's 248: 124, laid dithered (120).
    let own = in_light(laid(124.0, true));
    assert!(close(p(-0.6, 0.0, 0.8), [own; 3], 2e-3), "before the fog: its own colour: {:?} {own}", p(-0.6, 0.0, 0.8));
    // 2.5 m, half fog: the same own colour (the renderer fades nothing), the fog's colour at half over it.
    let half: [f32; 3] = fog.map(|c| in_light(laid(124.0, true) + laid(c * 0.5, true)));
    assert!(close(p(0.0, 0.0, 2.5), half, 2e-3), "half fog at 2.5 m: {:?} {half:?}", p(0.0, 0.0, 2.5));
    assert!(close(p(0.0, 0.7, 2.5), [own; 3], 2e-3), "a marked texel takes no fog's colour: {:?}", p(0.0, 0.7, 2.5));
    assert_eq!(p(0.0, -0.8, 6.0), d.rgb(2, 2), "past the fog's end: the sky");
}

/// A character in fog, as the game draws it: its light faded by the fog's ramp at its bone's depth, then the fog's
/// colour laid over it once for the whole character. So it fades toward the fog's colour as a wall beside it does, and
/// a pale character wholly in fog is the fog's colour, never brighter (it never glows out of the fog).
#[test]
fn a_character_fades_into_the_fog_and_never_glows_out_of_it() {
    let mut r = with_colours();
    add_picture(&mut r, "pictures3d/dark", &solid(40, 40, 40));
    // The wall's picture with the see-through mark, as the town's, so the game's fog lays its colour on it.
    add_picture(&mut r, "pictures3d/dark-marked", &see_through(40, 40, 40));
    let body = lit_square(&mut r, "body", "dark", facing(0.0, 0.0, 0.0, 0.4), [0.0, 0.0, -1.0]);
    let pale = lit_square(&mut r, "pale", "white", facing(0.0, 0.0, 0.0, 0.4), [0.0, 0.0, -1.0]);
    let wall = lit_square(&mut r, "wall-dark", "dark-marked", facing(0.0, 0.0, 0.0, 0.4), [0.0, 0.0, -1.0]);
    let character = |id: u64, mesh: &str, place: Transform| Character {
        id: Id(id),
        meshes: vec![Part { mesh: MeshName::new(mesh), bone: 0 }],
        bones: vec![place],
        look: Look::default(),
        cut: false,
    };
    let mut f = frame(vec![model(2, &wall, at(-0.6, 0.0, 3.0))]);
    f.characters = vec![character(1, &body, at(0.6, 0.0, 3.0)), character(3, &pale, at(0.0, -0.9, 4.2))];
    f.environment.fog = Fog { colour: [28.0 / 255.0; 3], ..street_fog() };
    let (w, h) = (64, 48);
    let d = draw(&mut r, &f, None, w, h, FLOAT);
    let (cx, cy) = pixel_of([0.6, 0.0, 3.0], w, h);
    let (wx, wy) = pixel_of([-0.6, 0.0, 3.0], w, h);
    // At 3 m: ramp step 24, (24 - 8) / 24 = 2/3 fog: the character and the wall both a third of their own colour (the
    // corner's 128 faded to 42, the texel's 40 times it 13) and two thirds of the fog's (18), each a write of its own.
    let fogged = 2.0f32 / 3.0;
    let corner = (128.0 * (1.0 - fogged)).floor();
    let mixed = in_light(laid(40.0 * corner / 128.0, false) + laid(28.0 * fogged, false));
    assert!((d.rgb(cx, cy)[0] - mixed).abs() < 1e-3, "the character: {:?} {mixed}", d.rgb(cx, cy));
    assert!((d.rgb(wx, wy)[0] - mixed).abs() < 1e-3, "the wall: {:?} {mixed}", d.rgb(wx, wy));
    // Past 4 m all fog: the white character is the fog's colour (lit plus the fog would be far brighter).
    let (px, py) = pixel_of([0.0, -0.9, 4.2], w, h);
    let fog = in_light(laid(28.0, false));
    assert!((d.rgb(px, py)[0] - fog).abs() < 1e-3, "wholly fogged, the fog's colour: {:?} {fog}", d.rgb(px, py));
}

/// The game's shade of a surface's corner by its point light, in the game's whole numbers (scene.wgsl `game_shade`,
/// Version 1's gfx/env.rs `normal_shade`), in 128ths, without the ambient light and the brightest: `o` the corner's
/// place from the light (metres), `n` its facing, `d` the light's direction, `s` the light's strength as the game set
/// it. In the game's 1/256 m the game projects the offset at distance 16: its factor q = 16 / (|o|^2 in whole 4096ths),
/// held just under 2 (131071 65536ths) at 8 or less. x = q s (d . o), y = q (n . -o), each held at 2047, cue = 16 q
/// (16 s in whole numbers) held at 4096; the shade is (x y + y (cue / 16)) / 32 - 16 (not below 0) plus the least of
/// x / 2 + cue / 4 and 48.
fn games_shade(o: [f32; 3], n: [f32; 3], d: [f32; 3], s: f32) -> f32 {
    let o = o.map(|v| v * 256.0);
    let r2 = (o[0] * o[0] + o[1] * o[1] + o[2] * o[2]).max(1.0);
    let depth = (r2 / 4096.0).floor().min(65535.0);
    let q = if depth <= 8.0 { 131071.0 / 65536.0 } else { 16.0 / depth };
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let x = (q * s * dot(d, o)).clamp(0.0, 2047.0).floor();
    let y = (q * dot(n, o.map(|v| -v))).clamp(0.0, 2047.0).floor();
    let cue = (16.0 * q * (16.0 * s).floor()).clamp(0.0, 4096.0).floor();
    let lit = ((x * y + y * (cue / 16.0).floor()) / 32.0).floor() - 16.0;
    lit.max(0.0) + ((x / 2.0).floor() + (cue / 4.0).floor()).min(48.0)
}

/// A light at the eye pointing ahead (+z), strength `s`.
fn light_ahead(s: f32) -> Light {
    Light {
        id: Id(1),
        kind: LightKind::Point,
        place: [0.0, 0.0, 0.0],
        direction: [0.0, 0.0, 1.0],
        colour: [1.0; 3],
        strength: s,
        source: "",
        carried: None,
    }
}

const AHEAD: [f32; 3] = [0.0, 0.0, 1.0];
const TOWARD: [f32; 3] = [0.0, 0.0, -1.0];

/// A surface is lit by the game's own formula at each corner, in its whole numbers, the corner's colour held at 255: a
/// wall facing a light straight ahead of it at 2, 4 and 8 metres is the game's shade at its corners (straight ahead at
/// 2 m 560 and at 4 m 150 of the game's 128ths), the light falling off with the square of the distance as the game's
/// does.
#[test]
fn a_lit_wall_takes_the_games_shade_at_each_distance() {
    let mut r = with_colours();
    add_picture(&mut r, "pictures3d/dark32", &solid(32, 32, 32));
    let wall = lit_square(&mut r, "wall-32", "dark32", facing(0.0, 0.0, 0.0, 0.1), TOWARD);
    assert_eq!(games_shade([0.0, 0.0, 2.0], TOWARD, AHEAD, 1.0), 560.0);
    assert_eq!(games_shade([0.0, 0.0, 4.0], TOWARD, AHEAD, 1.0), 150.0);
    let (w, h) = (64, 48);
    for (d, s) in [(2.0, 1.0), (4.0, 1.0), (8.0, 1.0), (4.0, 0.4)] {
        let mut f = frame(vec![model(1, &wall, at(0.0, 0.0, d))]);
        f.lights = vec![light_ahead(s)];
        f.environment = Environment { ambient: 0.0, tint: [1.0; 3], brightest: 8.0, fog: Fog::default(), brightness: 0.0 };
        let got = draw(&mut r, &f, None, w, h, FLOAT).rgb(w / 2, h / 2)[0];
        // Its four corners, 10 cm off the middle each way, take the same shade.
        let corner = games_shade([0.1, 0.1, d], TOWARD, AHEAD, s).min(255.0);
        let want = in_light(laid(32.0 * corner / 128.0, false));
        assert!((got - want).abs() <= 1e-3, "at {d} m, strength {s}: {got} against the game's {want} (corner {corner})");
    }
}

/// A character takes the light as the game lights one (Version 1's gfx/mesh.rs `set_point_light`), at each corner: the
/// surface formula at its part's middle facing the light, halved; a quarter of it (at most 40 128ths) whichever way it
/// faces and the rest by its facing toward the light, counted twice (the game's light row of 1 lights to 256). A part
/// facing the light squarely takes the quarter and twice the rest; the same part as a wall takes the surface's shade.
#[test]
fn a_character_takes_the_games_character_light() {
    let mut r = with_colours();
    add_picture(&mut r, "pictures3d/dark32", &solid(32, 32, 32));
    let part = lit_square(&mut r, "part-32", "dark32", facing(0.0, 0.0, 0.0, 0.1), TOWARD);
    let (w, h) = (64, 48);
    let lit = |r: &mut Renderer, as_character: bool| {
        let mut f = frame(Vec::new());
        if as_character {
            f.characters = vec![Character {
                id: Id(1),
                meshes: vec![Part { mesh: MeshName::new(&part), bone: 0 }],
                bones: vec![at(0.0, 0.0, 3.0)],
                look: Look::default(),
                cut: false,
            }];
        } else {
            f.models = vec![model(1, &part, at(0.0, 0.0, 3.0))];
        }
        f.lights = vec![light_ahead(1.0)];
        f.environment = Environment { ambient: 0.1, tint: [1.0; 3], brightest: 8.0, fog: Fog::default(), brightness: 0.0 };
        draw(r, &f, None, w, h, FLOAT).rgb(w / 2, h / 2)[0]
    };
    let (character, wall) = (lit(&mut r, true), lit(&mut r, false));
    let strength = (games_shade([0.0, 0.0, 3.0], TOWARD, AHEAD, 1.0) / 2.0).floor();
    let around = (strength / 4.0).floor().min(40.0);
    let corner = (128.0 * (0.1 + around / 128.0 + 2.0 * ((strength - around) / 128.0).min(1.4))).floor().min(255.0);
    let want_character = in_light(laid(32.0 * corner / 128.0, false));
    let corner = ((0.1f32 * 128.0).floor() + games_shade([0.1, 0.1, 3.0], TOWARD, AHEAD, 1.0)).min(255.0);
    let want_wall = in_light(laid(32.0 * corner / 128.0, false));
    assert!((character - want_character).abs() < 1e-3, "character {character}, the game's {want_character}");
    assert!((wall - want_wall).abs() < 1e-3, "wall {wall}, the game's {want_wall}");
}

/// A face stitched across a joint takes each corner's light from the part the corner belongs to, as the game lights
/// each part's corners once, in that part's light, and hands the lit corners on to the parts drawn after it (Version
/// 1's gfx/mesh.rs `light_normals`, `draw_lit_mesh`; docs/notes/shared-corners.md): two parts whose middles lie 3 m
/// and 5 m before the light meet along a line, and there the second part's stitched face is as bright as the first
/// part, at its far side as bright as the second. By the corners' light, the per-pixel light and the lamp alike. With no
/// light the game gives the part it draws one colour: the fog at the drawn part's own middle, across the whole face. The
/// part a light's bearer wears it on takes it only on the side it shines to (the owner's rule for Harry's torso; here
/// both faces look back at the light, so none), and its corners keep that on the face stitched to it: Harry's neck.
#[test]
fn a_face_stitched_across_a_joint_is_lit_by_each_corners_own_part() {
    let mut r = with_colours();
    add_picture(&mut r, "pictures3d/dark32", &solid(32, 32, 32));
    // Both parts stand at 3 m; the second's bone 2 m behind them.
    let bones = [at(0.0, 0.0, 3.0), at(0.0, 0.0, 5.0)];
    let corner = |x: f32, y: f32, bone: u16| [x, y, if bone == 0 { 0.0 } else { -2.0 }];
    let mut face = |name: &str, x: [f32; 2], b: [u16; 2]| {
        let corners = [corner(x[0], -0.3, b[0]), corner(x[1], -0.3, b[1]), corner(x[0], 0.3, b[0]), corner(x[1], 0.3, b[1])];
        let one = Square { corners, material: 0, bones: [b[0], b[1], b[0], b[1]], texels: [1.0, 1.0] };
        let mut m = mesh(&[one], vec![material("pictures3d/dark32", Blend::Opaque, false)], 128);
        m.bounds = [-1.0, -0.3, -2.0, 1.0, 0.3, 0.0];
        add_mesh(&mut r, &format!("meshes/{name}"), &m);
    };
    face("first", [-0.6, 0.0], [0, 0]);
    face("stitched", [0.0, 0.6], [0, 1]);
    face("second", [0.0, 0.6], [1, 1]);
    let (w, h) = (320, 240);
    let draw_parts = |r: &mut Renderer, parts: [(&str, u16); 2], light: Option<Light>, fog: Fog| {
        let mut f = frame(Vec::new());
        f.characters = vec![Character {
            id: Id(1),
            meshes: parts.iter().map(|(m, bone)| Part { mesh: MeshName::new(&format!("meshes/{m}")), bone: *bone }).collect(),
            bones: bones.to_vec(),
            look: Look::default(),
            cut: false,
        }];
        f.lights = light.into_iter().collect();
        f.environment = Environment { ambient: 0.4, tint: [1.0; 3], brightest: 8.0, fog, brightness: 0.0 };
        let d = draw(r, &f, None, w, h, FLOAT);
        // Just before the joint, just past it, and at the stitched face's far side.
        [-0.02, 0.02, 0.58].map(|x| {
            let (px, py) = pixel_of([x, 0.0, 3.0], w, h);
            d.rgb(px, py)[0]
        })
    };
    let worn = Some(engine::scene::Carried { by: Id(1), casting_bones: 0, held: Id(2), bone: 0 });
    for (lighting, way, carried) in [("off", "today", None), ("on", "today", None), ("on", "lamp", None), ("on", "today", worn), ("on", "lamp", worn)] {
        let mut looks = engine::looks::Looks::default();
        looks.general.set("lighting", lighting).unwrap();
        looks.general.set("lighting.way", way).unwrap();
        r.set_looks(looks);
        let light = Some(Light { source: "flashlight", carried, ..light_ahead(0.6) });
        let [first, second, _] = draw_parts(&mut r, [("first", 0), ("second", 1)], light, Fog::default());
        assert!((first - second).abs() > 0.4 * first.min(second), "{lighting} {way}: the two parts' lights are apart ({first}, {second})");
        let [before, past, far] = draw_parts(&mut r, [("first", 0), ("stitched", 1)], light, Fog::default());
        let step = 0.06 * (first - second).abs();
        assert_eq!(before, first, "{lighting} {way}: the first part's own face is as it was");
        assert!((past - before).abs() < step, "{lighting} {way}: no line at the joint ({before} before it, {past} past it)");
        assert!((far - second).abs() < step, "{lighting} {way}: the second part's own corners in its own light ({far}, {second})");
        // No light: the fog fades the part drawn as one, at its own middle (5 m: wholly in this fog but its last 16th).
        let [_, past, far] = draw_parts(&mut r, [("first", 0), ("stitched", 1)], None, street_fog());
        assert_eq!(past, far, "{lighting} {way}: with no light the stitched face has one colour");
    }
}

/// A surface takes the light on the side that faces it: the ground under a light two metres over it takes the game's
/// whole shade (here past its brightest, 2: held there, and the white texel at white); the same ground facing down (its
/// back to the light) keeps the ambient light and only the game's light near the light, which needs no facing (here its
/// most, 48 128ths).
#[test]
fn a_surface_takes_the_light_on_its_front_only() {
    let mut r = with_colours();
    // Wound to face up, toward the eye (a face turned away is not drawn); only the normals differ.
    let corners = [[-6.0, 1.5, 14.0], [6.0, 1.5, 14.0], [-6.0, 1.5, 0.0], [6.0, 1.5, 0.0]];
    let front = lit_square(&mut r, "front", "white", corners, [0.0, -1.0, 0.0]);
    let back = lit_square(&mut r, "back", "white", corners, [0.0, 1.0, 0.0]);
    let light = Light {
        id: Id(1),
        kind: LightKind::Point,
        place: [0.0, -0.5, 4.0],
        direction: [0.0, 1.0, 0.0],
        colour: [1.0; 3],
        strength: 1.0,
        source: "",
        carried: None,
    };
    let (w, h) = (128, 96);
    let pool = |r: &mut Renderer, ground: &str| {
        let mut f = frame(vec![model(1, ground, at(0.0, 0.0, 0.0))]);
        f.lights = vec![light];
        f.environment = Environment { ambient: 0.05, tint: [1.0; 3], brightest: 2.0, fog: Fog::default(), brightness: 0.0 };
        let d = draw(r, &f, None, w, h, FLOAT);
        let (px, py) = pixel_of([0.0, 1.5, 4.0], w, h);
        d.rgb(px, py)[0]
    };
    let (lit, unlit) = (pool(&mut r, &front), pool(&mut r, &back));
    assert_eq!(lit, 1.0, "the front under the light: past the brightest, held, the white texel at white");
    let corner = (0.05f32 * 128.0).floor() + games_shade([0.0, 2.0, 0.0], [0.0, 1.0, 0.0], [0.0, 1.0, 0.0], 1.0);
    assert_eq!(corner, 54.0, "the ambient light's 6 and the near light's 48");
    let want = in_light(laid(248.0 * corner / 128.0, false));
    assert!((unlit - want).abs() < 1e-3, "its back to the light: the ambient and the near light, whole 128ths ({unlit} against {want})");
}

/// The blood's marks: a drop's first light (drawn only where no blood is yet) is not drawn where a marking pass drew.
#[test]
fn a_draw_only_where_unmarked_skips_the_marked_pixels() {
    let mut r = with_colours();
    if !r.gpu().depth_stencil {
        eprintln!("THIS CARD KEEPS NO STENCIL BESIDE A FLOAT DEPTH: the marks are not kept.");
        return;
    }
    let wall = coloured_square(&mut r, "blue", 50.0);
    let places = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    let item = |id: u64, x: f32, picture: &str, mark: Mark| Item {
        id: Id(id),
        shape: Shape::Sprite { place: [x, 0.0, 4.0], size: [1.0, 1.0], places, from_corner: false },
        picture: PictureName::new(picture),
        colour: [1.0; 3],
        blend: Blend::Add,
        dither: false,
        mark: Some(mark),
        bands: None,
        lit: false,
        nearer: 0.0,
        ordered_at: None,
        ordered_nearer: None,
        layer: 0,
        cut: false,
        flame: false,
        light: None,
    };
    add_picture(&mut r, "pictures3d/red-see", &see_through(255, 0, 0));
    add_picture(&mut r, "pictures3d/green-see", &see_through(0, 255, 0));
    let mut f = frame(vec![model(1, &wall, at(0.0, 0.0, 6.0))]);
    f.items = vec![item(1, -0.3, "pictures3d/red-see", Mark::Raise), item(2, 0.3, "pictures3d/green-see", Mark::Once)];
    let (w, h) = (64, 48);
    let d = draw(&mut r, &f, None, w, h, SRGB);
    d.save("marks");
    let p = |x| {
        let (px, py) = pixel_of([x, 0.0, 4.0], w, h);
        d.rgb(px, py)
    };
    assert_eq!(p(-0.6), [255.0, 0.0, 255.0], "the marking pass alone");
    assert_eq!(p(0.0), [255.0, 0.0, 255.0], "both: the unmarked-only pass skips the marked pixel");
    assert_eq!(p(0.6), [0.0, 255.0, 255.0], "the unmarked-only pass alone");

    // Drawn only where unmarked and marking where it draws (the gun smoke's fog): of two laid over one another only
    // the first draws where they overlap, each alone where it alone lies.
    f.items = vec![item(1, -0.3, "pictures3d/red-see", Mark::Once), item(2, 0.3, "pictures3d/green-see", Mark::Once)];
    let d = draw(&mut r, &f, None, w, h, SRGB);
    let p = |x| {
        let (px, py) = pixel_of([x, 0.0, 4.0], w, h);
        d.rgb(px, py)
    };
    assert_eq!(p(-0.6), [255.0, 0.0, 255.0], "the first alone");
    assert_eq!(p(0.0), [255.0, 0.0, 255.0], "both: the second skips what the first marked");
    assert_eq!(p(0.6), [0.0, 255.0, 255.0], "the second alone");
}

/// The picture's marks, as Version 1's every write leaves them: a draw only where unmarked skips a wall whose texels
/// carry the see-through mark (drawn solid, they still mark their pixels) and draws over one whose texels do not, and it
/// marks what it draws, so a second such draw over it is skipped too.
#[test]
fn a_draw_only_where_unmarked_skips_texels_with_the_see_through_mark() {
    let mut r = with_colours();
    if !r.gpu().depth_stencil {
        eprintln!("THIS CARD KEEPS NO STENCIL BESIDE A FLOAT DEPTH: the marks are not kept.");
        return;
    }
    add_picture(&mut r, "pictures3d/blue-marked", &see_through(0, 0, 255));
    let marked = "meshes/square-blue-marked";
    add_mesh(&mut r, marked, &mesh(&[square(facing(0.0, 0.0, 0.0, 0.5), 0)], vec![material("pictures3d/blue-marked", Blend::Opaque, false)], 128));
    let plain = coloured_square(&mut r, "blue", 0.5);
    add_picture(&mut r, "pictures3d/red-see", &see_through(255, 0, 0));
    add_picture(&mut r, "pictures3d/green-see", &see_through(0, 255, 0));
    let places = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    let item = |id: u64, x: f32, picture: &str| Item {
        id: Id(id),
        shape: Shape::Sprite { place: [x, 0.0, 4.0], size: [0.6, 0.6], places, from_corner: false },
        picture: PictureName::new(picture),
        colour: [1.0; 3],
        blend: Blend::Add,
        dither: false,
        mark: Some(Mark::Once),
        bands: None,
        lit: false,
        nearer: 0.0,
        ordered_at: None,
        ordered_nearer: None,
        layer: 0,
        cut: false,
        flame: false,
        light: None,
    };
    let mut f = frame(vec![model(1, marked, at(-0.9, 0.0, 6.0)), model(2, &plain, at(0.9, 0.0, 6.0))]);
    f.items = vec![item(1, -0.6, "pictures3d/green-see"), item(2, 0.6, "pictures3d/green-see"), item(3, 0.6, "pictures3d/red-see")];
    let (w, h) = (64, 48);
    let d = draw(&mut r, &f, None, w, h, SRGB);
    d.save("texel-marks");
    let p = |x| {
        let (px, py) = pixel_of([x, 0.0, 4.0], w, h);
        d.rgb(px, py)
    };
    assert_eq!(p(-0.6), [0.0, 0.0, 255.0], "the marked wall: skipped");
    assert_eq!(p(0.6), [0.0, 255.0, 255.0], "the unmarked wall: the first drawn, the second skipped where it marked");
}

/// A see-through shape in fog (a fence's) lays its fog's second write over its whole outline where the picture holds
/// no mark: through its clear texels an unmarked thing behind takes the fog's colour once more, a marked one (the town's
/// texels) does not.
#[test]
fn a_see_through_shapes_fog_lands_on_what_is_unmarked_through_its_clear_texels() {
    let mut r = renderer();
    if !r.gpu().depth_stencil {
        eprintln!("THIS CARD KEEPS NO STENCIL BESIDE A FLOAT DEPTH: the marks are not kept.");
        return;
    }
    add_picture(&mut r, "pictures3d/plain", &solid(128, 128, 128));
    add_picture(&mut r, "pictures3d/marked", &see_through(128, 128, 128));
    add_picture(&mut r, "pictures3d/fence", &picture(2, 1, &[[255, 0, 0, draw2d::Texel::SEE_THROUGH], [0, 0, 0, draw2d::Texel::CLEAR]]));
    for wall in ["plain", "marked"] {
        add_mesh(&mut r, &format!("meshes/{wall}"), &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material(&format!("pictures3d/{wall}"), Blend::Opaque, false)], 128));
    }
    let fence = Square { corners: facing(0.0, 0.0, 0.0, 0.5), material: 0, bones: [0; 4], texels: [2.0, 1.0] };
    add_mesh(&mut r, "meshes/fence", &mesh(&[fence], vec![material("pictures3d/fence", Blend::Add, true)], 128));
    let (w, h) = (64, 48);
    let (hx, hy) = pixel_of([0.25, 0.0, 2.0], w, h);
    let mut seen = |wall: &str, fence: bool| {
        let mut models = vec![model(1, &format!("meshes/{wall}"), at(0.0, 0.0, 3.0))];
        if fence {
            models.push(model(2, "meshes/fence", at(0.0, 0.0, 2.0)));
        }
        let mut f = frame(models);
        f.environment.fog = street_fog();
        draw(&mut r, &f, None, w, h, FLOAT).rgb(hx, hy)
    };
    let (plain, plain_through) = (seen("plain", false), seen("plain", true));
    let (marked, marked_through) = (seen("marked", false), seen("marked", true));
    assert_eq!(marked_through, marked, "a marked wall through the clear texel: untouched");
    assert!((0..3).all(|k| plain_through[k] > plain[k] + 0.01), "an unmarked wall through it takes the fog: {plain_through:?} over {plain:?}");
}

/// In a black fog with a light the game draws a see-through shape of a room as a plain quad (Version 1's gfx/mesh.rs
/// `draw_shaded_mesh`: `draw_lit_quad`, no layer of fog of its own): its texels leave their own marks alone, so a draw
/// only where unmarked still lands on its texel without the mark. With a fog's colour it is marked all over.
#[test]
fn a_see_through_shape_in_a_black_fog_with_a_light_leaves_its_texels_marks_alone() {
    let mut r = with_colours();
    if !r.gpu().depth_stencil {
        eprintln!("THIS CARD KEEPS NO STENCIL BESIDE A FLOAT DEPTH: the marks are not kept.");
        return;
    }
    add_mesh(&mut r, "meshes/grate", &mesh(&[square(facing(0.0, 0.0, 0.0, 0.5), 0)], vec![material("pictures3d/red", Blend::Add, true)], 128));
    add_picture(&mut r, "pictures3d/green-see", &see_through(0, 255, 0));
    let places = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    let light = Item {
        id: Id(9),
        shape: Shape::Sprite { place: [0.0, 0.0, 1.5], size: [0.4, 0.4], places, from_corner: false },
        picture: PictureName::new("pictures3d/green-see"),
        colour: [1.0; 3],
        blend: Blend::Add,
        dither: false,
        mark: Some(Mark::Once),
        bands: None,
        lit: false,
        nearer: 0.0,
        ordered_at: None,
        ordered_nearer: None,
        layer: 0,
        cut: false,
        flame: false,
        light: None,
    };
    let (w, h) = (64, 48);
    let (cx, cy) = pixel_of([0.0, 0.0, 1.5], w, h);
    let mut seen = |colour: [f32; 3]| {
        let mut f = frame(vec![model(1, "meshes/grate", at(0.0, 0.0, 2.0))]);
        f.items = vec![light.clone()];
        f.lights = vec![light_ahead(1.0)];
        f.environment.fog = Fog { colour, ..street_fog() };
        draw(&mut r, &f, None, w, h, FLOAT).rgb(cx, cy)
    };
    let black = seen([0.0; 3]);
    assert!(black[1] > 0.5, "black fog, a light: the unmarked texel takes the draw only where unmarked: {black:?}");
    let grey = seen(street_fog().colour);
    assert!(grey[1] < 0.1, "a fog's colour: the shape marked all over, the draw skipped: {grey:?}");
}

/// A plain face of a room in a fog the game lays as a layer of its own: that layer is drawn first, solid, over the
/// face's whole outline (Version 1's gfx/mesh.rs `draw_fogged_quad`), so through its clear texels the fog's layer shows,
/// not what is behind; with no fog, or a black fog with a light, what is behind shows.
#[test]
fn a_plain_faces_clear_texels_show_the_fogs_layer() {
    let mut r = with_colours();
    add_picture(&mut r, "pictures3d/holed", &picture(2, 1, &[[255, 0, 0, draw2d::Texel::SOLID], [0, 0, 0, draw2d::Texel::CLEAR]]));
    let face = Square { corners: facing(0.0, 0.0, 0.0, 0.5), material: 0, bones: [0; 4], texels: [2.0, 1.0] };
    add_mesh(&mut r, "meshes/holed", &mesh(&[face], vec![material("pictures3d/holed", Blend::Opaque, false)], 128));
    let wall = coloured_square(&mut r, "blue", 9.0);
    let (w, h) = (64, 48);
    let (hx, hy) = pixel_of([0.25, 0.0, 2.0], w, h);
    let mut seen = |fog: Option<Fog>, lit: bool| {
        let mut f = frame(vec![model(1, &wall, at(0.0, 0.0, 3.0)), model(2, "meshes/holed", at(0.0, 0.0, 2.0))]);
        if let Some(fog) = fog {
            f.environment.fog = fog;
        }
        if lit {
            f.lights = vec![light_ahead(1.0)];
        }
        draw(&mut r, &f, None, w, h, FLOAT).rgb(hx, hy)
    };
    let clear = seen(None, false);
    assert!(clear[2] > clear[0] + 0.05, "no fog: the blue wall through the clear texel: {clear:?}");
    let fogged = seen(Some(street_fog()), false);
    // At 2 m a third of the fog: the fog's colour (108, 100, 116) by a third (36, 33, 38), one write in the game's 5
    // bits a channel: a dark grey, the blue wall behind not seen.
    assert!((0..3).all(|k| (fogged[k] - in_light(laid(32.0, false))).abs() < 4e-3), "the fog's layer through the clear texel: {fogged:?}");
    let black = seen(Some(Fog { colour: [0.0; 3], ..street_fog() }), true);
    assert!(black[2] > black[0] + 0.05, "a black fog with a light: one plain quad, the wall through it: {black:?}");
}

/// A character's texel with the see-through mark takes none of the fog's colour: the game lays a character's fog as a
/// quad of its own over it once drawn, only where the picture is unmarked (Version 1's anim/skeleton.rs `draw`,
/// gfx/env.rs `draw_fog_quad`), so a marked texel keeps its colour faded by the fog alone.
#[test]
fn a_characters_marked_texel_takes_no_fogs_colour() {
    let mut r = with_colours();
    add_picture(&mut r, "pictures3d/dark", &solid(40, 40, 40));
    add_picture(&mut r, "pictures3d/dark-marked", &see_through(40, 40, 40));
    let plain = lit_square(&mut r, "plain", "dark", facing(0.0, 0.0, 0.0, 0.4), [0.0, 0.0, -1.0]);
    let marked = lit_square(&mut r, "marked", "dark-marked", facing(0.0, 0.0, 0.0, 0.4), [0.0, 0.0, -1.0]);
    let character = |id: u64, mesh: &str, place: Transform| Character {
        id: Id(id),
        meshes: vec![Part { mesh: MeshName::new(mesh), bone: 0 }],
        bones: vec![place],
        look: Look::default(),
        cut: false,
    };
    let mut f = frame(Vec::new());
    f.characters = vec![character(1, &plain, at(-0.6, 0.0, 3.0)), character(2, &marked, at(0.6, 0.0, 3.0))];
    f.environment.fog = Fog { colour: [28.0 / 255.0; 3], ..street_fog() };
    let (w, h) = (64, 48);
    let d = draw(&mut r, &f, None, w, h, FLOAT);
    let p = |x: f32| {
        let (px, py) = pixel_of([x, 0.0, 3.0], w, h);
        d.rgb(px, py)[0]
    };
    // At 3 m two thirds fog: the corner's 128 faded to 42, the texel's 40 times it 13.
    let fogged = 2.0f32 / 3.0;
    let corner = (128.0 * (1.0 - fogged)).floor();
    let faded = in_light(laid(40.0 * corner / 128.0, false));
    let mixed = in_light(laid(40.0 * corner / 128.0, false) + laid(28.0 * fogged, false));
    assert!((p(-0.6) - mixed).abs() < 1e-3, "unmarked: faded, the fog's colour over it: {} {mixed}", p(-0.6));
    assert!((p(0.6) - faded).abs() < 1e-3, "marked: faded alone: {} {faded}", p(0.6));
}

/// A depth bias draws a thing nearer in depth only: in front of what it lies on, never moved on the screen.
#[test]
fn a_nearer_item_is_drawn_over_what_it_lies_on() {
    let mut r = with_colours();
    let wall = coloured_square(&mut r, "blue", 50.0);
    let places = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    let mut f = frame(vec![model(1, &wall, at(0.0, 0.0, 4.0))]);
    let item = |nearer: f32| Item {
        id: Id(1),
        shape: Shape::Sprite { place: [0.0, 0.0, 4.05], size: [1.0, 1.0], places, from_corner: false },
        picture: PictureName::new("pictures3d/red"),
        colour: [1.0; 3],
        blend: Blend::Opaque,
        dither: false,
        mark: None,
        bands: None,
        lit: false,
        nearer,
        ordered_at: None,
        ordered_nearer: None,
        layer: 0,
        cut: false,
        flame: false,
        light: None,
    };
    let (w, h) = (64, 48);
    f.items = vec![item(0.0)];
    assert_eq!(draw(&mut r, &f, None, w, h, SRGB).rgb(32, 24), BLUE, "just behind the wall: hidden");
    f.items = vec![item(0.125)];
    assert_eq!(draw(&mut r, &f, None, w, h, SRGB).rgb(32, 24), RED, "an eighth of a metre nearer: over it");
}

/// An item the game draws in front of everything is seen whatever stands nearer, at every depth (never cut away at the
/// near plane by a rounding), and it draws the layer of its picture it names.
#[test]
fn an_item_in_front_is_seen_over_everything_from_its_own_layer() {
    let mut r = with_colours();
    let two = Picture { width: 1, height: 1, layers: 2, texels: vec![255, 0, 0, draw2d::Texel::SOLID, 0, 255, 0, draw2d::Texel::SOLID] };
    add_picture(&mut r, "pictures3d/two", &two);
    let wall = coloured_square(&mut r, "blue", 50.0);
    let places = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    let (w, h) = (64, 48);
    for k in 0..200 {
        let z = 1.5 + k as f32 * 0.0371;
        let mut f = frame(vec![model(1, &wall, at(0.0, 0.0, 1.0))]);
        let mut it = plain_item(Shape::Sprite { place: [0.0, 0.0, z], size: [z, z], places, from_corner: false });
        it.picture = PictureName::new("pictures3d/two");
        it.layer = 1;
        f.items = vec![it.clone()];
        assert_eq!(draw(&mut r, &f, None, w, h, SRGB).rgb(32, 24), BLUE, "behind the wall at {z}: hidden");
        it.nearer = engine::scene::IN_FRONT;
        f.items = vec![it];
        assert_eq!(draw(&mut r, &f, None, w, h, SRGB).rgb(32, 24), GREEN, "in front of everything at {z}, its second layer");
    }
}

/// A subtract (every one, as the console held every write; `SubtractHeld` the same) takes nothing past black from what
/// is added over it after: the acid's light over what it took away, the lens flare's spot under its light.
#[test]
fn a_subtract_held_at_black_takes_nothing_from_what_is_added_after() {
    let mut r = with_colours();
    add_picture(&mut r, "pictures3d/glow", &see_through(255, 255, 255));
    let (w, h) = (64, 48);
    let places = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    let piece = |id: u64, blend: Blend, grey: f32| {
        let mut it = plain_item(Shape::Sprite { place: [0.0, 0.0, 4.0], size: [1.0, 1.0], places, from_corner: false });
        (it.id, it.picture, it.blend, it.colour) = (Id(id), PictureName::new("pictures3d/glow"), blend, [grey; 3]);
        it
    };
    let drawn = |r: &mut Renderer, pieces: Vec<Item>| {
        let mut f = frame(vec![]);
        f.items = pieces;
        draw(r, &f, None, w, h, SRGB).rgb(32, 24)
    };
    let half = drawn(&mut r, vec![piece(1, Blend::Add, 0.5)]);
    assert!(half[0] > 100.0 && half[0] < 250.0, "half grey: {half:?}");
    let held = drawn(&mut r, vec![piece(1, Blend::SubtractHeld, 0.5), piece(2, Blend::Add, 0.5)]);
    assert_eq!(held, half, "taken from black and held there, then added: half grey");
    let plain = drawn(&mut r, vec![piece(1, Blend::Subtract, 0.5), piece(2, Blend::Add, 0.5)]);
    assert_eq!(plain, half, "a plain subtract held as well: half grey");
}

/// An add is held at white before anything is drawn over it, as the console held every write: half grey, a white added
/// (white, held), half taken away: half grey again, never what the sum past white would leave (white).
#[test]
fn an_add_held_at_white_shows_nothing_past_white_through_a_subtract_after() {
    let mut r = with_colours();
    add_picture(&mut r, "pictures3d/glow", &see_through(255, 255, 255));
    let (w, h) = (64, 48);
    let places = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    let piece = |id: u64, blend: Blend, grey: f32| {
        let mut it = plain_item(Shape::Sprite { place: [0.0, 0.0, 4.0], size: [1.0, 1.0], places, from_corner: false });
        (it.id, it.picture, it.blend, it.colour) = (Id(id), PictureName::new("pictures3d/glow"), blend, [grey; 3]);
        it
    };
    let drawn = |r: &mut Renderer, pieces: Vec<Item>| {
        let mut f = frame(vec![]);
        f.items = pieces;
        draw(r, &f, None, w, h, SRGB).rgb(32, 24)
    };
    // (White less half of white: the game's 248 less 120, 128, a step over half's 120.)
    let white_less_half = drawn(&mut r, vec![piece(1, Blend::Add, 1.0), piece(2, Blend::Subtract, 0.5)]);
    assert!(white_less_half[0] > 100.0 && white_less_half[0] < 160.0, "{white_less_half:?}");
    let held = drawn(&mut r, vec![piece(1, Blend::Add, 0.5), piece(2, Blend::Add, 1.0), piece(3, Blend::Subtract, 0.5)]);
    assert_eq!(held, white_less_half, "half grey, white added and held, half taken: white less half, never white");
    let quarter = drawn(&mut r, vec![piece(1, Blend::Add, 1.0), piece(2, Blend::AddQuarter, 1.0), piece(3, Blend::Subtract, 0.5)]);
    assert_eq!(quarter, white_less_half, "a quarter added is held at white as well");
}

/// A whole model the rules make see-through blends every face and every texel by its look's blend, a clear (black)
/// texel too, as the game marks every colour of its palette; made solid, no face blends and a black texel marked
/// see-through is clear, as the game takes every colour's mark away; as loaded, each as its model holds them.
#[test]
fn a_whole_model_made_see_through_or_solid_follows_the_games_marks() {
    let mut r = with_colours();
    // Two texels: red marked see-through, then black marked see-through (left), or red solid, then clear (right).
    add_picture(&mut r, "pictures3d/marked", &picture(2, 1, &[[255, 0, 0, draw2d::Texel::SEE_THROUGH], [0, 0, 0, draw2d::Texel::SEE_THROUGH]]));
    add_picture(&mut r, "pictures3d/plain", &picture(2, 1, &[[255, 0, 0, draw2d::Texel::SOLID], [0, 0, 0, draw2d::Texel::CLEAR]]));
    let s = Square { corners: facing(0.0, 0.0, 0.0, 1.0), material: 0, bones: [0; 4], texels: [2.0, 1.0] };
    add_mesh(&mut r, "meshes/marked", &mesh(&[s], vec![material("pictures3d/marked", Blend::Average, true)], 128));
    let s = Square { corners: facing(0.0, 0.0, 0.0, 1.0), material: 0, bones: [0; 4], texels: [2.0, 1.0] };
    add_mesh(&mut r, "meshes/plain", &mesh(&[s], vec![material("pictures3d/plain", Blend::Opaque, false)], 128));
    let back = coloured_square(&mut r, "green", 9.0);
    let (w, h) = (64, 48);
    let (lx, ly) = pixel_of([-0.5, 0.0, 3.0], w, h);
    let (rx, ry) = pixel_of([0.5, 0.0, 3.0], w, h);
    let seen = |r: &mut Renderer, mesh: &str, blend: Blend, whole: Option<bool>| {
        let mut m = model(1, mesh, at(0.0, 0.0, 3.0));
        (m.look.blend, m.look.whole) = (blend, whole);
        let d = draw(r, &frame(vec![m, model(2, &back, at(0.0, 0.0, 6.0))]), None, w, h, SRGB);
        (d.rgb(lx, ly), d.rgb(rx, ry))
    };
    // As loaded: the marked texels blend by the material's average; the plain model is solid red, then clear.
    let (red_half, black_half) = seen(&mut r, "meshes/marked", Blend::Opaque, None);
    assert!(red_half[0] > 0.0 && red_half[1] > 0.0 && black_half[0] == 0.0 && black_half[1] < GREEN[1], "{red_half:?} {black_half:?}");
    assert_eq!(seen(&mut r, "meshes/plain", Blend::Opaque, None), (RED, GREEN));
    // Made see-through (averaged): every texel half over what is behind, the clear one as black.
    assert_eq!(seen(&mut r, "meshes/plain", Blend::Average, Some(true)), (red_half, black_half));
    // Made solid: no face blends, the marked red is solid, the marked black clear.
    assert_eq!(seen(&mut r, "meshes/marked", Blend::Opaque, Some(false)), (RED, GREEN));
}

/// A part the game draws at a fixed place of its order (`Material::ordered_at`: the drains' water, taken away from what
/// is behind it and held at black): it is seen only where nothing stands nearer than that place, however near it lies
/// itself; it takes away what is ordered farther than it, and nothing from what is ordered nearer or drawn at its own
/// depth after it.
#[test]
fn a_part_at_a_fixed_place_of_the_order_blends_there() {
    let mut r = with_colours();
    add_picture(&mut r, "pictures3d/glow", &see_through(255, 255, 255));
    let water = Material { ordered_at: 20.0, ..material("pictures3d/glow", Blend::SubtractHeld, true) };
    add_mesh(&mut r, "meshes/water", &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![water], 128));
    let wall = coloured_square(&mut r, "blue", 0.5);
    let (w, h) = (64, 48);
    let places = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    let glow = |id: u64, x: f32, ordered_at: Option<f32>| {
        let mut it = plain_item(Shape::Sprite { place: [x, 0.0, 4.0], size: [0.6, 0.6], places, from_corner: false });
        (it.id, it.picture, it.blend, it.colour, it.ordered_at) = (Id(id), PictureName::new("pictures3d/glow"), Blend::Add, [0.5; 3], ordered_at);
        it
    };
    // The water 3 m ahead over the whole picture; a wall at 5 m on the left; three glows at 4 m: one at its own depth,
    // one ordered behind the water's place, one ordered before it.
    let scene = |with_water: bool| {
        let mut models = vec![model(1, &wall, at(-1.2, 0.0, 5.0))];
        if with_water {
            models.push(model(2, "meshes/water", at(0.0, 0.0, 3.0)));
        }
        let mut f = frame(models);
        f.items = vec![glow(1, 0.0, None), glow(2, 0.6, Some(25.0)), glow(3, 1.2, Some(15.0))];
        f
    };
    let (dry, wet) = (draw(&mut r, &scene(false), None, w, h, SRGB), draw(&mut r, &scene(true), None, w, h, SRGB));
    let at_place = |d: &Drawn, x: f32, z: f32| {
        let (px, py) = pixel_of([x, 0.0, z], w, h);
        d.rgb(px, py)
    };
    assert_eq!(at_place(&wet, -1.2, 5.0), at_place(&dry, -1.2, 5.0), "the wall stands nearer than the water's place: untouched");
    assert_eq!(at_place(&wet, 0.0, 4.0), at_place(&dry, 0.0, 4.0), "the glow at its own depth is added after the water, whole");
    assert_eq!(at_place(&wet, 1.2, 4.0), at_place(&dry, 1.2, 4.0), "the glow ordered nearer is added after the water, whole");
    let (taken, whole) = (at_place(&wet, 0.6, 4.0), at_place(&dry, 0.6, 4.0));
    assert!(taken[0] < whole[0], "the glow ordered farther is taken away: {taken:?} of {whole:?}");
    assert_eq!(taken, at_place(&wet, -0.5, 4.0), "down to what the water leaves of nothing: held at black");
}

/// Of the things the game links at one fixed place of its order (`Item::ordered_at`) the one handed over first is
/// drawn over the later ones, whole, wherever the camera stands: the flashlight's reflection in the sewers' water over
/// the solid ring of its glow. They had the place's one depth, and the card's rounding broke the reflection into shards.
/// Handed over last, it lies under the ring; a subtract handed over before an add takes away from it.
#[test]
fn of_things_at_one_fixed_place_the_first_handed_over_lies_over_the_others() {
    let mut r = with_colours();
    add_picture(&mut r, "pictures3d/glow", &see_through(255, 255, 255));
    let (w, h) = (320, 240);
    let places = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    let placed = |id: u64, it: Item| Item { id: Id(id), ordered_at: Some(20.03125), ..it };
    let light = |blend: Blend, colour: [f32; 3]| {
        let shape = Shape::Sprite { place: [0.0, 1.0, 4.0], size: [2.0, 1.5], places, from_corner: false };
        placed(100, Item { picture: PictureName::new("pictures3d/glow"), blend, colour, ..plain_item(shape) })
    };
    // The ring: eight solid green sections of the water's surface 1.5 m under the camera, their corners from place to place.
    let ring = |step: f32| -> Vec<Item> {
        let on = |angle: f32, far: f32| [step + far * angle.sin(), 1.5, 3.5 + step * 0.7 + far * angle.cos()];
        let turn = std::f32::consts::TAU / 8.0;
        let quad = |k: u32| {
            let (a, b) = (k as f32 * turn, (k + 1) as f32 * turn);
            let shape = Shape::Shaded { corners: [on(a, 0.2), on(b, 0.2), on(a, 2.2), on(b, 2.2)], places: [[0.0; 2]; 4], colours: [[0, 60, 0]; 4] };
            placed(k as u64, plain_item(shape))
        };
        (0..8).map(quad).collect()
    };
    let seen = |r: &mut Renderer, items: Vec<Item>| {
        let mut f = frame(vec![]);
        f.items = items;
        draw(r, &f, None, w, h, SRGB)
    };
    let red = light(Blend::Add, [0.5, 0.0, 0.0]);
    let pixels = || (0..h).flat_map(|y| (0..w).map(move |x| (x, y)));
    let alone = seen(&mut r, vec![red.clone()]);
    for step in 0..12 {
        let ring = ring(step as f32 * 0.037 - 0.2);
        let water = seen(&mut r, ring.clone());
        let over = seen(&mut r, [vec![red.clone()], ring.clone()].concat());
        let under = seen(&mut r, [ring.clone(), vec![red.clone()]].concat());
        let both = pixels().filter(|&(x, y)| alone.rgb(x, y)[0] > 0.0 && water.rgb(x, y)[1] > 0.0).count();
        assert!(both > 2000, "the reflection and the ring share {both} pixels");
        let lost = pixels().filter(|&(x, y)| over.rgb(x, y)[0] != alone.rgb(x, y)[0]).count();
        assert_eq!(lost, 0, "step {step}: pixels of the reflection handed over first that the ring hides");
        let left = pixels().filter(|&(x, y)| water.rgb(x, y)[1] > 0.0 && under.rgb(x, y)[0] > 0.0).count();
        assert_eq!(left, 0, "step {step}: pixels of the reflection handed over last that show over the ring");
    }
    // (Each at the same corners is one thing, a pass each: here the two stand a hair apart.)
    let mut taken = light(Blend::SubtractHeld, [1.0; 3]);
    let Shape::Sprite { size, .. } = &mut taken.shape else { unreachable!() };
    size[0] += 0.01;
    let middle = pixel_of([0.0, 1.0, 4.0], w, h);
    assert_eq!(seen(&mut r, vec![taken.clone(), red.clone()]).rgb(middle.0, middle.1), BLACK, "the subtract handed over first is laid last");
    assert!(seen(&mut r, vec![red, taken]).rgb(middle.0, middle.1)[0] > 0.0, "the add handed over first is laid last");
}

/// However many things share a fixed place, all are drawn within it (a 32nd of a metre): the last over a wall at the
/// next place, the first under a wall just nearer; and of solid ones the first handed over is the one seen.
#[test]
fn things_at_one_fixed_place_stay_within_it() {
    let mut r = with_colours();
    let (w, h) = (64, 48);
    let wall = coloured_square(&mut r, "blue", 1.0);
    let many: Vec<Item> = (0..100)
        .map(|k| {
            // (The first ones on the left, the last alone on the right.)
            let x = if k == 99 { 0.6 } else { -0.6 + k as f32 * 0.0001 };
            let shape = Shape::Shaded { corners: facing(x, 0.0, 3.0, 0.4), places: [[0.0; 2]; 4], colours: [if k == 0 { [128, 0, 0] } else { [0, 128, 0] }; 4] };
            Item { id: Id(k), ordered_at: Some(20.0), ..plain_item(shape) }
        })
        .collect();
    let mut seen = |z: f32| {
        // (The wall as wide as the picture at `z`.)
        let mut m = model(1, &wall, at(0.0, 0.0, z));
        m.world.rotation = [[9.0, 0.0, 0.0], [0.0, 9.0, 0.0], [0.0, 0.0, 1.0]];
        let mut f = frame(vec![m]);
        f.items = many.clone();
        let d = draw(&mut r, &f, None, w, h, SRGB);
        [-0.6, 0.6].map(|x| {
            let (px, py) = pixel_of([x, 0.0, 3.0], w, h);
            d.rgb(px, py)
        })
    };
    let [first, last] = seen(20.0 + 1.0 / 32.0 + 0.001);
    assert!(first[0] > 0.0 && first[1] == 0.0 && last[1] > 0.0, "over the wall at the next place, the first seen: {first:?} {last:?}");
    let [first, last] = seen(19.999);
    assert!(first == last && first[2] > 0.0 && first[0] == 0.0, "a wall nearer than the place hides them all: {first:?} {last:?}");
}

/// The game's question (`Frame::sight`), as the console asked it: a white pixel of the game's screen at its place,
/// everything the step draws over it but what the game draws in front of everything; still white, in sight. A wall or
/// glass (averaged) or a subtract in front hides it; an add leaves white white; the in-front pieces come after the
/// question. Each answer is the step's that asked; a step that asks nothing, or about a place behind the camera, is
/// answered "not in sight".
#[test]
fn a_place_is_in_sight_while_its_white_pixel_stays_white() {
    let mut r = with_colours();
    let wall = coloured_square(&mut r, "blue", 1.0);
    add_picture(&mut r, "pictures3d/glass", &see_through(0, 0, 255));
    add_picture(&mut r, "pictures3d/glow", &see_through(255, 255, 255));
    let sight = r.sight();
    assert_eq!(sight.answer(), None, "nothing asked yet");
    let (w, h) = (64, 48);
    let places = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    let in_front_at = |z: f32, picture: &str, blend: Blend| {
        let mut it = plain_item(Shape::Sprite { place: [0.0, 0.0, z], size: [1.0, 1.0], places, from_corner: false });
        (it.picture, it.blend) = (PictureName::new(picture), blend);
        it
    };
    let behind = 2.0 / 256.0;
    let mut step = 0u64;
    // The white pixel's place: the light's, the game's 2/256 m farther.
    let white_at = |p: [f32; 3]| Some([p[0], p[1], p[2] + behind]);
    let mut ask = |r: &mut Renderer, place: Option<[f32; 3]>, wall_at: Option<f32>, items: Vec<Item>| {
        step += 1;
        let mut f = frame(wall_at.map(|z| model(1, &wall, at(0.0, 0.0, z))).into_iter().collect());
        f.items = items;
        f.clock.step = step;
        f.sight = place.map(|place| engine::scene::Probe { place });
        r.ask(&f);
        let (of, seen) = sight.answer().expect("an answer");
        assert_eq!(of, step, "the answer of the step that asked");
        seen
    };
    let light = white_at([0.0, 0.0, 6.0]);
    assert!(ask(&mut r, light, None, vec![]), "nothing drawn over it");
    assert!(!ask(&mut r, light, Some(4.0), vec![]), "behind the wall");
    assert!(ask(&mut r, white_at([0.0, 0.0, 3.0]), Some(4.0), vec![]), "before the wall");
    assert!(ask(&mut r, white_at([3.0, 0.0, 6.0]), Some(4.0), vec![]), "beside the wall, nothing drawn there");
    // The game's 2/256 m: a wall a 256th of a metre behind the light stands nearer than its white pixel; three, not.
    assert!(!ask(&mut r, white_at([0.0, 0.0, 4.0 - 1.0 / 256.0]), Some(4.0), vec![]), "a 256th before the wall");
    assert!(ask(&mut r, white_at([0.0, 0.0, 4.0 - 3.0 / 256.0]), Some(4.0), vec![]), "three 256ths before the wall");
    assert!(!ask(&mut r, light, None, vec![in_front_at(3.0, "pictures3d/glass", Blend::Average)]), "behind glass");
    assert!(!ask(&mut r, light, None, vec![in_front_at(3.0, "pictures3d/glass", Blend::Subtract)]), "behind a subtract");
    assert!(ask(&mut r, light, None, vec![in_front_at(3.0, "pictures3d/glow", Blend::Add)]), "behind an add: still white");
    assert!(ask(&mut r, light, None, vec![in_front_at(7.0, "pictures3d/glass", Blend::Average)]), "glass behind it");
    let mut spot = in_front_at(6.0, "pictures3d/glass", Blend::SubtractHeld);
    spot.nearer = engine::scene::IN_FRONT;
    assert!(ask(&mut r, light, None, vec![spot]), "the game's in-front pieces come after the question");
    assert!(!ask(&mut r, Some([0.0, 0.0, -2.0]), None, vec![]), "behind the camera");
    assert!(!ask(&mut r, None, None, vec![]), "a step that asks nothing");
    assert!(ask(&mut r, light, None, vec![]), "asked again");
}

/// The question through a cut-out (a wire fence's texels): the white pixel behind a solid texel is hidden, behind a
/// clear one (a hole) in sight, behind a see-through one hidden (averaged over white), on either side of a texel's
/// edge by its own texel. The pixel asked is the game's own (`camera.screen`'s), on the line through the place: the
/// same answer whatever size the pictures are drawn at, and between them.
#[test]
fn a_cut_out_in_front_hides_the_place_by_its_texel_there() {
    let mut r = with_colours();
    // A fence of four texels across: solid, clear, see-through, clear.
    let texels = [[255, 0, 0, draw2d::Texel::SOLID], [0, 0, 0, draw2d::Texel::CLEAR], [0, 0, 255, draw2d::Texel::SEE_THROUGH], [0, 0, 0, draw2d::Texel::CLEAR]];
    add_picture(&mut r, "pictures3d/fence", &picture(4, 1, &texels));
    let s = Square { corners: facing(0.0, 0.0, 0.0, 1.0), material: 0, bones: [0; 4], texels: [4.0, 1.0] };
    add_mesh(&mut r, "meshes/fence", &mesh(&[s], vec![material("pictures3d/fence", Blend::Average, true)], 128));
    let sight = r.sight();
    let mut step = 0u64;
    // The white pixel at depth 6 behind the fence at 3, seen through the fence's place `x` (metres across at 3).
    let mut ask = |r: &mut Renderer, x: f32| {
        step += 1;
        let mut f = frame(vec![model(1, "meshes/fence", at(0.0, 0.0, 3.0))]);
        f.clock.step = step;
        f.sight = Some(engine::scene::Probe { place: [2.0 * x, 0.0, 6.0] });
        r.ask(&f);
        let (of, seen) = sight.answer().expect("an answer");
        assert_eq!(of, step);
        seen
    };
    // The texels span half a metre each: -1 to -0.5 solid, to 0 clear, to 0.5 see-through, to 1 clear.
    let expect = [(-0.75, false, "a solid texel"), (-0.25, true, "a hole"), (0.25, false, "a see-through texel"), (0.75, true, "a hole")];
    for (w, h) in [(64, 48), (3024, 1964), (320, 240)] {
        for &(x, seen, what) in &expect {
            assert_eq!(ask(&mut r, x), seen, "behind {what} at {x}, after a picture of {w}x{h}");
        }
        // Across the edge between the solid texel and the hole, under a fiftieth of a game pixel to either side (a game
        // pixel is 1.3 cm across at 3 m): each side by its own texel.
        assert!(!ask(&mut r, -0.5 - 0.0002), "just on the solid texel");
        assert!(ask(&mut r, -0.5 + 0.0002), "just in the hole");
        let _ = draw(&mut r, &frame(vec![model(1, "meshes/fence", at(0.0, 0.0, 3.0))]), None, w, h, SRGB);
    }
}

// ---- Version 1's Full Color, sharp ----

/// A 5-bit colour as the disc reader widens it to 8 bits.
fn widened(c: u8) -> u8 {
    c << 3 | c >> 2
}

/// A square (`half` metres to each side) with a 1x1 picture of the 5-bit colour `c5`, dithered by the game or not,
/// its corners' shade `shade`.
fn five_bit_square(r: &mut Renderer, name: &str, c5: [u8; 3], dither: bool, shade: u8, half: f32) -> String {
    let picture = format!("pictures3d/{name}");
    add_picture(r, &picture, &solid(widened(c5[0]), widened(c5[1]), widened(c5[2])));
    let mesh_name = format!("meshes/{name}");
    let m = Material { dither, ..material(&picture, Blend::Opaque, false) };
    add_mesh(r, &mesh_name, &mesh(&[square(facing(0.0, 0.0, 0.0, half), 0)], vec![m], shade));
    mesh_name
}

/// A value of the picture's (0 .. 248) as an 8-bit output shows it.
fn byte(y: f32) -> f32 {
    (shown(y) * 255.0).round()
}

/// Whether `got` (a floating-point output's pixel, in light) is the game's whole values `want` (0 .. 255), each to
/// within a third of one of the game's own steps.
fn is_exactly(got: [f32; 3], want: [f32; 3]) -> bool {
    (0..3).all(|k| (got[k] - in_light(want[k])).abs() < (in_light(want[k] + 1.0) - in_light(want[k] - 1.0)) / 6.0)
}

/// Version 1's Full Color: a texel's 5 bits come out exactly; a shape the game does not dither keeps the console's own
/// value, its 5 bits; one it dithers keeps its whole value, 4 lower (as light as the console's picture on average), by
/// its material's flag or its thing's look; and no dither is drawn: a flat shape is one colour at every pixel.
#[test]
fn each_write_is_laid_as_version_1s_full_color() {
    let mut r = renderer();
    let c5 = [3, 17, 29];
    let whole = five_bit_square(&mut r, "five", c5, false, 128, 50.0);
    let (w, h) = (320, 240);
    let pixel = |r: &mut Renderer, m: Model, format| draw(r, &frame(vec![m]), None, w, h, format).rgb(100, 100);
    let got = pixel(&mut r, model(1, &whole, at(0.0, 0.0, 5.0)), FLOAT);
    assert!(is_exactly(got, c5.map(|c| c as f32 * 8.0)), "the texel as it is: {got:?}");
    // Shade 96: (c << 3) x 96 >> 7 = 6 c: 18, 102, 174.
    let plain = five_bit_square(&mut r, "five-plain", c5, false, 96, 50.0);
    let got = pixel(&mut r, model(1, &plain, at(0.0, 0.0, 5.0)), FLOAT);
    assert!(is_exactly(got, [16.0, 96.0, 168.0]), "not dithered: its 5 bits: {got:?}");
    let dithered = five_bit_square(&mut r, "five-dithered", c5, true, 96, 50.0);
    let got = pixel(&mut r, model(1, &dithered, at(0.0, 0.0, 5.0)), FLOAT);
    assert!(is_exactly(got, [14.0, 98.0, 170.0]), "dithered by its material: its whole value, 4 lower: {got:?}");
    let mut by_look = model(1, &plain, at(0.0, 0.0, 5.0));
    by_look.look.dither = true;
    let got = pixel(&mut r, by_look, FLOAT);
    assert!(is_exactly(got, [14.0, 98.0, 170.0]), "dithered by its thing's look: {got:?}");
    // Near black and at white it stays between them: 3 less 4 is black, white stays the game's white.
    let dim = five_bit_square(&mut r, "five-dim", [1, 1, 31], true, 48, 50.0);
    let got = pixel(&mut r, model(1, &dim, at(0.0, 0.0, 5.0)), FLOAT);
    assert!(is_exactly(got, [0.0, 0.0, 89.0]), "{got:?}");
    for format in [FLOAT, SRGB] {
        let d = draw(&mut r, &frame(vec![model(1, &dithered, at(0.0, 0.0, 5.0))]), None, w, h, format);
        assert!((0..h).all(|y| (0..w).all(|x| d.rgb(x, y) == d.rgb(100, 100))), "one colour at every pixel: no dither drawn");
    }
    // A plain 8-bit output (a headless run's picture) holds the screen's values exactly.
    let got = pixel(&mut r, model(1, &dithered, at(0.0, 0.0, 5.0)), wgpu::TextureFormat::Rgba8Unorm);
    assert_eq!(got, [byte(14.0), byte(98.0), byte(170.0)]);
    // A 2D fill of (100, 37, 255) is a write like any other: the console's own values, its 5 bits (12, 4, 31), as the
    // screen shows them.
    let mut canvas = Canvas::new(Screen { width: 320, height: 224 });
    canvas.add(fill(0, Blend::Opaque, rect(0, 0, 320, 224), Rgb { r: 100, g: 37, b: 255 }));
    let d = draw(&mut r, &frame(vec![]), Some(&canvas), w, h, wgpu::TextureFormat::Rgba8Unorm);
    assert_eq!(d.rgb(7, 9), [99.0, 33.0, 255.0]);
}

/// Version 1's `on_screen`, in its whole numbers: a whole value y of the picture's shows as y + y / 32, one more from
/// 28 of each 32 on.
fn version_1_shows(y: u32) -> u32 {
    y + (y >> 5) + u32::from(y & 31 >= 28)
}

/// A 2D shaded quad over the whole screen, each corner `rgb`.
fn shaded(layer: u16, blend: Blend, dither: bool, rgb: Rgb) -> Draw {
    let p = |x, y| draw2d::Point { x, y };
    let corners = draw2d::Corners::Four([p(0, 0), p(320, 0), p(0, 224), p(320, 224)]);
    Draw { layer, blend, dither, kind: DrawKind(0), shape: draw2d::Shape::Shaded { corners, rgb: [rgb; 4] } }
}

fn grey(v: u8) -> Rgb {
    Rgb { r: v, g: v, b: v }
}

/// One rule for the 3D and the 2D: every whole value of the picture's, 0 to 248, reaches the screen as Version 1's
/// Full Color shows it (24 as 24, 28 as 29, 32 as 33, 248 as 255), whether a 3D shape wrote it or a 2D one.
#[test]
fn every_value_reaches_the_screen_as_version_1_shows_it() {
    let mut r = renderer();
    let plain = wgpu::TextureFormat::Rgba8Unorm;
    let (w, h) = (32, 24);
    assert_eq!([0, 24, 27, 28, 31, 32, 124, 248].map(version_1_shows), [0, 24, 27, 29, 32, 33, 128, 255]);
    // The 2D: a shaded shape the game dithers keeps its value 4 lower, so the byte y + 4 writes the value y. The same
    // bytes on a plain 8-bit output and on one that takes light (the window's: the card's own encoding gives them back).
    for y in 0..=248u32 {
        let mut canvas = Canvas::new(Screen { width: 320, height: 224 });
        canvas.add(shaded(0, Blend::Opaque, true, grey((y + 4) as u8)));
        for format in [plain, SRGB] {
            let d = draw(&mut r, &frame(vec![]), Some(&canvas), w, h, format);
            assert_eq!(d.rgb(16, 12), [version_1_shows(y) as f32; 3], "the 2D's value {y} ({format:?})");
        }
        assert_eq!(byte(y as f32), version_1_shows(y) as f32, "the tests' own rule at {y}");
    }
    // The 3D: a white texel times a corner's shade s is 248 s / 128, dithered 4 lower.
    for shade in [1u8, 13, 16, 17, 31, 64, 77, 101, 128] {
        let name = format!("screen-{shade}");
        let square = five_bit_square(&mut r, &name, [31, 31, 31], true, shade, 50.0);
        let y = (248 * shade as u32 / 128).saturating_sub(4);
        let d = draw(&mut r, &frame(vec![model(1, &square, at(0.0, 0.0, 5.0))]), None, w, h, plain);
        assert_eq!(d.rgb(16, 12), [version_1_shows(y) as f32; 3], "the 3D's value {y}");
    }
}

/// The 2D's writes by the same rule as the 3D's: a shape the game does not dither keeps its 5 bits and one it dithers
/// its value 4 lower; a shape of one colour is never dithered; a picture's texel as it is keeps its own colour (the
/// console's 5 bits, or a movie's 24 bits byte for byte); a tinted texel is cut to 5 bits; the blends work on the
/// whole values, an average losing 4 and a quarter-add 12.
#[test]
fn the_2d_is_laid_by_the_same_rule() {
    let mut r = renderer();
    let plain = wgpu::TextureFormat::Rgba8Unorm;
    let (w, h) = (32, 24);
    let screen = Screen { width: 320, height: 224 };
    let pixel = |r: &mut Renderer, draws: &[Draw]| {
        let mut canvas = Canvas::new(screen);
        for d in draws {
            canvas.add(*d);
        }
        draw(r, &frame(vec![]), Some(&canvas), w, h, plain).rgb(16, 12)
    };
    // A mid grey of 128: not dithered its 5 bits (16: 132 on the screen), dithered 124 (128 on the screen).
    assert_eq!(pixel(&mut r, &[shaded(0, Blend::Opaque, false, grey(128))]), [132.0; 3]);
    assert_eq!(pixel(&mut r, &[shaded(0, Blend::Opaque, true, grey(128))]), [128.0; 3]);
    // A fill has no shading to dither, whatever the draw says.
    let mut flat = fill(0, Blend::Opaque, rect(0, 0, 320, 224), grey(128));
    flat.dither = true;
    assert_eq!(pixel(&mut r, &[flat]), [132.0; 3]);
    // Added and subtracted on the whole values: 96 (the fill's 100 at its 5 bits) and the dithered 30's 26.
    let back = fill(5, Blend::Opaque, rect(0, 0, 320, 224), grey(100));
    assert_eq!(pixel(&mut r, &[back, shaded(0, Blend::Add, true, grey(30))]), [byte(96.0 + 26.0); 3]);
    assert_eq!(pixel(&mut r, &[back, shaded(0, Blend::Subtract, true, grey(30))]), [byte(96.0 - 26.0); 3]);
    // Averaged, as Version 1 averages: half of (96 + 26 - 4); an odd sum's half dropped, half of (96 + 27 - 4); a new
    // value under 4 takes its 4 off the sum, half of (96 + 2 - 4). Over a value whose sum with it is under 4: black.
    assert_eq!(pixel(&mut r, &[back, shaded(0, Blend::Average, true, grey(30))]), [byte(59.0); 3]);
    assert_eq!(pixel(&mut r, &[back, shaded(0, Blend::Average, true, grey(31))]), [byte(59.0); 3]);
    assert_eq!(pixel(&mut r, &[back, shaded(0, Blend::Average, true, grey(6))]), [byte(47.0); 3]);
    let dark = fill(5, Blend::Opaque, rect(0, 0, 320, 224), grey(0));
    assert_eq!(pixel(&mut r, &[dark, shaded(0, Blend::Average, true, grey(6))]), [0.0; 3]);
    // Two averages one over the other: each on what the one before left, its half dropped (half of (59 + 26 - 4)).
    let first = shaded(1, Blend::Average, true, grey(30));
    assert_eq!(pixel(&mut r, &[back, first, shaded(0, Blend::Average, true, grey(30))]), [byte(40.0); 3]);
    // A quarter added: 96 + (61 - 4 - 12) / 4, the fraction dropped.
    assert_eq!(pixel(&mut r, &[back, shaded(0, Blend::AddQuarter, true, grey(61))]), [byte(96.0 + 11.0); 3]);
    // The title's mist where it is thin: a dithered 4 or less adds nothing.
    assert_eq!(pixel(&mut r, &[back, shaded(0, Blend::Add, true, grey(4))]), [byte(96.0); 3]);
    // A picture: every byte as it is (a movie's 24 bits), and the console's 5 bits widened among them.
    let mut textures = Textures::new();
    let texels: Vec<[u8; 4]> = (0..=255u8).map(|b| [b, 255 - b, b, draw2d::Texel::SOLID]).collect();
    let tex = textures.add(draw2d::Picture { width: 256, height: 1, texels });
    r.sync_textures(&mut textures);
    let p = |x, y| draw2d::Point { x, y };
    let whole = |tint: Tint, dither: bool| {
        let shape = draw2d::Shape::Picture { tex, src: rect(0, 0, 256, 1), dst: [p(0, 0), p(320, 0), p(0, 224), p(320, 224)], tint };
        let mut canvas = Canvas::new(Screen { width: 320, height: 224 });
        canvas.add(Draw { layer: 0, blend: Blend::Opaque, dither, kind: DrawKind(0), shape });
        canvas
    };
    let d = draw(&mut r, &frame(vec![]), Some(&whole(Tint::NONE, false)), 256, 192, plain);
    for b in 0..=255u32 {
        assert_eq!(d.rgb(b, 100), [b as f32, (255 - b) as f32, b as f32], "the byte {b} as it is");
    }
    // Tinted at half (64 of 128), not dithered: the texel's 5 bits times the tint, cut to 5 bits again.
    let d = draw(&mut r, &frame(vec![]), Some(&whole(Tint { r: 0.5, g: 0.5, b: 0.5 }, false)), 256, 192, plain);
    for v in 0..32u32 {
        let b = v << 3 | v >> 2;
        let cut = (v * 8 * 64 / 128) / 8 * 8;
        assert_eq!(d.rgb(b, 100)[0], version_1_shows(cut) as f32, "the 5-bit {v} at half");
    }
    // Tinted at half and dithered: the texel's 5 bits times the tint, its whole value 4 lower.
    let d = draw(&mut r, &frame(vec![]), Some(&whole(Tint { r: 0.5, g: 0.5, b: 0.5 }, true)), 256, 192, plain);
    for v in 0..32u32 {
        let b = v << 3 | v >> 2;
        assert_eq!(d.rgb(b, 100)[0], version_1_shows((v * 4).saturating_sub(4)) as f32, "the 5-bit {v} at half, dithered");
    }
    // Dithered at its own tint (Version 1: a shape tinted 128 with the dither on, the inventory's portrait): the
    // texel's value 4 lower.
    let d = draw(&mut r, &frame(vec![]), Some(&whole(Tint::NONE, true)), 256, 192, plain);
    for v in 0..32u32 {
        let b = v << 3 | v >> 2;
        assert_eq!(d.rgb(b, 100)[0], version_1_shows((v * 8).saturating_sub(4)) as f32, "the 5-bit {v} dithered");
    }
}

/// The 2D pictures without their dither (`Picture::smooth_2d`; docs/notes/smooth-2d.md): off, a picture is drawn as
/// before; on, a texel of the console's 5-bit colours is the mean of itself and its neighbours within one 5-bit step
/// (each channel), so a dithered area of 10s and 11s is one colour between them, an edge to 20 stays where it is, a
/// flat area keeps its own byte, and a movie's 24-bit texels and the text are as before.
#[test]
fn the_2d_pictures_lose_their_dither_and_keep_their_edges() {
    use gpu::picture::Picture;
    let mut r = renderer();
    let plain = wgpu::TextureFormat::Rgba8Unorm;
    let widened = |c: u8| c << 3 | c >> 2;
    // 64 x 16 texels: columns 0-31 a checker of 10 and 11 (green 12 everywhere), 32-63 a flat 20; the last row a movie's
    // bytes (101, 57, 203).
    let (tw, th) = (64u32, 16u32);
    let texels: Vec<[u8; 4]> = (0..th)
        .flat_map(|y| (0..tw).map(move |x| (x, y)))
        .map(|(x, y)| {
            if y == th - 1 {
                [101, 57, 203, draw2d::Texel::SOLID]
            } else if x < 32 {
                let c = if (x + y) % 2 == 0 { 10 } else { 11 };
                [widened(c), widened(12), widened(c), draw2d::Texel::SOLID]
            } else {
                [widened(20), widened(12), widened(20), draw2d::Texel::SOLID]
            }
        })
        .collect();
    let mut textures = Textures::new();
    let tex = textures.add(draw2d::Picture { width: tw, height: th, texels });
    r.sync_textures(&mut textures);
    let p = |x, y| draw2d::Point { x, y };
    let mut canvas = Canvas::new(Screen { width: 64, height: 16 });
    let shape = draw2d::Shape::Picture { tex, src: rect(0, 0, 64, 16), dst: [p(0, 0), p(64, 0), p(0, 16), p(64, 16)], tint: Tint::NONE };
    canvas.add(Draw { layer: 0, blend: Blend::Opaque, dither: false, kind: DrawKind(0), shape });
    // Drawn texel for pixel (the 4:3 of 64 x 48 is the game's 64 x 16 screen, each texel 1 x 3 pixels).
    let shot = |r: &mut Renderer, on: bool| {
        r.set_picture(Picture { smooth_2d: on, ..Picture::PLAIN });
        draw(r, &frame(vec![]), Some(&canvas), 64, 48, plain)
    };
    let off = shot(&mut r, false);
    let on = shot(&mut r, true);
    assert_eq!(off.rgb(10, 15), [widened(11) as f32, widened(12) as f32, widened(11) as f32].map(|v| v), "off: the texel as it is");
    // The checker's inside: the mean of 10s and 11s (5 of one and 4 of the other), the green its own byte.
    for (x, y) in [(10u32, 15u32), (11, 15), (20, 21)] {
        let got = on.rgb(x, y);
        assert!((got[0] - 86.0).abs() <= 1.5 && got[0] == got[2], "the checker at ({x}, {y}) is one colour between 82 and 90: {got:?}");
        assert_eq!(got[1], widened(12) as f32, "a flat channel keeps its own byte");
    }
    // The edge to the flat 20: each side as it is.
    assert_eq!(on.rgb(33, 15), off.rgb(33, 15), "the flat 20 by the edge");
    assert_eq!(on.rgb(40, 15), [widened(20) as f32, widened(12) as f32, widened(20) as f32]);
    // A movie's texels: as before.
    assert_eq!(on.rgb(40, 46), off.rgb(40, 46), "a movie's 24-bit texel as it is");
    // Drawn dithered at its own tint (a close-up, Version 1's): its 5 bits times 8, 4 lower; the checker 10.44 or
    // 10.56 of them (83.6 or 84.4, less 4) where today it is 76 or 84; the flat 20 as today.
    let mut dithered = Canvas::new(Screen { width: 64, height: 16 });
    dithered.add(Draw { layer: 0, blend: Blend::Opaque, dither: true, kind: DrawKind(0), shape });
    r.set_picture(Picture { smooth_2d: true, ..Picture::PLAIN });
    let d_on = draw(&mut r, &frame(vec![]), Some(&dithered), 64, 48, plain);
    r.set_picture(Picture::PLAIN);
    let d_off = draw(&mut r, &frame(vec![]), Some(&dithered), 64, 48, plain);
    for x in [10u32, 11] {
        assert_eq!(d_on.rgb(x, 15)[0], version_1_shows(80) as f32, "dithered, the checker at ({x}, 15) one colour between");
    }
    assert_eq!([d_off.rgb(10, 15)[0], d_off.rgb(11, 15)[0]], [version_1_shows(84) as f32, version_1_shows(76) as f32]);
    assert_eq!(d_on.rgb(40, 15), d_off.rgb(40, 15), "dithered, the flat 20 as today");
}

/// Sharp: a texture reads its own texels, nearest (every pixel of a magnified picture is one texel's colour, never a
/// mix of two), at the place the depth gives (on a shape tilted away, the texels meet where the shape's middle is, not
/// at the middle of its picture on the screen).
#[test]
fn textures_read_their_own_texels_by_depth() {
    let mut r = with_colours();
    add_picture(&mut r, "pictures3d/two", &picture(2, 1, &[[255, 0, 0, draw2d::Texel::SOLID], [0, 255, 0, draw2d::Texel::SOLID]]));
    let tilted = [[-1.0, -0.5, 2.0], [1.0, -0.5, 8.0], [-1.0, 0.5, 2.0], [1.0, 0.5, 8.0]];
    let m = mesh(&[Square { texels: [2.0, 1.0], ..square(tilted, 0) }], vec![material("pictures3d/two", Blend::Opaque, false)], 128);
    add_mesh(&mut r, "meshes/tilted", &m);
    let (w, h) = (320, 240);
    let d = draw(&mut r, &frame(vec![model(1, "meshes/tilted", at(0.0, 0.0, 0.0))]), None, w, h, SRGB);
    d.save("texels-by-depth");
    let row = h / 2 - 4;
    assert!((0..w).all(|x| [RED, GREEN, BLACK].contains(&d.rgb(x, row))), "every pixel one texel's colour");
    let boundary = (0..w).find(|&x| d.rgb(x, row) == GREEN).unwrap() as i32;
    // Its middle (x 0, 5 m deep) is on the screen's middle column; its picture's middle on the screen is far to the left.
    assert!((boundary - 160).abs() <= 2, "the texels meet where x is 0: column {boundary}");
}

/// Sharp: a shape's edge is where its corners are, exactly (no whole-pixel corners): a move too small to cross a pixel
/// of the game's own 320 still moves an edge somewhere, and each edge is hard (a pixel is the shape's colour or what is
/// behind, never between).
#[test]
fn corners_are_exact_and_edges_hard() {
    let mut r = with_colours();
    let s = coloured_square(&mut r, "red", 1.0);
    let (w, h) = (640, 480);
    let mut seen = std::collections::HashSet::new();
    for i in 0..16 {
        let d = draw(&mut r, &frame(vec![model(1, &s, at(0.3137 + i as f32 * 0.002, 0.0, 4.0))]), None, w, h, SRGB);
        assert!((0..w).all(|x| [RED, BLACK].contains(&d.rgb(x, h / 2))), "a hard edge");
        let red: Vec<u32> = (0..w).filter(|&x| d.rgb(x, h / 2) == RED).collect();
        seen.insert((red[0], red[red.len() - 1]));
    }
    assert!(seen.len() > 1, "exact edges move with the square: {seen:?}");
}

/// A sign's two sides at the same place (the first street's road signs): only the side facing the eye is drawn, as the
/// original drew them, so the two never fight over the same pixels while the camera moves.
#[test]
fn of_two_sides_in_one_place_only_the_one_facing_the_eye_is_drawn() {
    let mut r = with_colours();
    let front = facing(0.0, 0.0, 3.0, 0.5);
    // The back: the same corners wound the other way (left and right swapped), so it faces away from the eye.
    let back = [front[1], front[0], front[3], front[2]];
    let front = lit_square(&mut r, "sign-front", "red", front, [0.0, 0.0, -1.0]);
    let back = lit_square(&mut r, "sign-back", "blue", back, [0.0, 0.0, 1.0]);
    let (w, h) = (64, 48);
    for order in [[&front, &back], [&back, &front]] {
        let f = frame(vec![model(1, order[0], at(0.0, 0.0, 0.0)), model(2, order[1], at(0.0, 0.0, 0.0))]);
        let d = draw(&mut r, &f, None, w, h, FLOAT);
        let (x, y) = pixel_of([0.0, 0.0, 3.0], w, h);
        let [red, _, blue] = d.rgb(x, y);
        assert!(red > 0.5 && blue < 0.01, "the front alone: {:?}", d.rgb(x, y));
    }
}

// ---- The game's Brightness Level ----

/// The game's Brightness Level: its grey (its level x 8 + 4 of 255 at full, less where the place darkens) is one of the
/// game's 2D draws, added, the dithered shape it is, 4 lower (Level 3's 28 adds 24; the darkening alley's 7 adds 3,
/// its 13 adds 9, and 4 or less adds none), shown no brighter than white, in its place among the 2D: over the world
/// and over the 2D behind it (the park's tint, taken off the world first), under the 2D in front of it, and nowhere
/// outside the screen.
#[test]
fn the_brightness_levels_grey_is_one_of_the_2d_draws() {
    let mut r = with_colours();
    add_picture(&mut r, "pictures3d/grey40", &solid(40, 40, 40));
    let wall = lit_square(&mut r, "graded", "grey40", facing(0.0, 0.0, 0.0, 8.0), TOWARD);
    let bright = coloured_square(&mut r, "white", 0.5);
    let f = frame(vec![model(1, &wall, at(0.0, 0.0, 4.0)), model(2, &bright, at(1.5, 0.0, 3.0))]);
    let with_grey = |grey: u8, tint: bool| {
        let mut canvas = Canvas::new(Screen { width: 320, height: 224 });
        canvas.add(fill(0, Blend::Opaque, rect(0, 0, 80, 224), Rgb::default()));
        let corners = [(0, 0), (320, 0), (0, 224), (320, 224)].map(|(x, y)| draw2d::Point { x, y });
        let rgb = [Rgb { r: grey, g: grey, b: grey }; 4];
        let shape = draw2d::Shape::Shaded { corners: draw2d::Corners::Four(corners), rgb };
        canvas.add(Draw { layer: 18, blend: Blend::Add, dither: true, kind: DrawKind(0), shape });
        if tint {
            canvas.add(fill(19, Blend::Subtract, rect(0, 0, 320, 224), Rgb { r: 0, g: 8, b: 48 }));
        }
        canvas
    };
    // A wide output: bars beside the 4:3 picture (160 to 800 of 960).
    let (w, h) = (960, 480);
    let d = draw(&mut r, &f, Some(&with_grey(28, false)), w, h, SRGB);
    d.save("brightness-level");
    assert_eq!(d.rgb(480, 240), [byte(40.0 + 24.0); 3], "the wall with the grey over it");
    let (px, py) = pixel_of([1.5, 0.0, 3.0], 640, 480);
    assert_eq!(d.rgb(160 + px, py), [255.0; 3], "white with the grey: no brighter than white");
    assert_eq!(d.rgb(200, 240), BLACK, "the 2D in front takes none of it");
    assert_eq!((d.rgb(80, 240), d.rgb(880, 240)), (BLACK, BLACK), "nor the bars beside the picture");
    for (grey, adds) in [(7, 3.0), (13, 9.0), (19, 15.0), (4, 0.0), (2, 0.0)] {
        let d = draw(&mut r, &f, Some(&with_grey(grey, false)), w, h, SRGB);
        assert_eq!(d.rgb(480, 240), [byte(40.0 + adds); 3], "the grey {grey} adds {adds}");
    }
    let d = draw(&mut r, &f, Some(&with_grey(28, true)), w, h, SRGB);
    assert_eq!(d.rgb(480, 240), [byte(40.0 + 24.0), byte(32.0 + 24.0), byte(24.0)], "the tint behind it, then the grey");
    let mut nothing = frame(vec![]);
    nothing.environment.fog = street_fog();
    nothing.screen_effects = false;
    assert_eq!(draw(&mut r, &nothing, None, w, h, SRGB).rgb(480, 240), BLACK, "no sky without the world");
    nothing.screen_effects = true;
    assert_ne!(draw(&mut r, &nothing, None, w, h, SRGB).rgb(480, 240), BLACK, "the sky with the world");
}

/// Version 1's Black Level on one pixel's bytes (reference/v1 frontend `black_level_pixel`, lit_places
/// `fog_kept_pixel`), in f64 as Version 1 works it: the grey `b` taken from what is over the fog `fog`, only the greys,
/// then COLOR `v`.
fn version_1_black_level(p: [f32; 3], fog: [f32; 3], b: f64, v: f64) -> [f32; 3] {
    let c: [f64; 3] = p.map(f64::from);
    let f: [f64; 3] = std::array::from_fn(|k| f64::from(fog[k]).min(c[k]));
    let colourful = |c: &[f64; 3]| {
        let (mx, mn) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
        if mx > 0.0 { (mx - mn) / mx } else { 0.0 }
    };
    let round8 = |x: f64| (x.clamp(0.0, 255.0) + 0.5).floor();
    let mut w: [f64; 3] = std::array::from_fn(|k| c[k] - f[k]);
    if b != 0.0 {
        let be = b * (1.0 - colourful(&w));
        if be > 0.0 {
            w = w.map(|x| round8((x - be) * 255.0 / (255.0 - be)));
        }
    }
    let c: [f64; 3] = std::array::from_fn(|k| f[k] + w[k]);
    let k = 1.0 + v / 100.0 * (1.0 - colourful(&c));
    let lum = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
    c.map(|x| round8(lum + (x - lum) * k) as f32)
}

/// Black Level (Version 1's; off unless set: the picture exactly as the game draws it): on the bytes the screen shows,
/// the grey the game laid taken back to black (a grey loses all of it, a coloured pixel less) and COLOR by the
/// Brightness Level; a lit place (the world drawn, no grey) loses a fixed amount with its fog left as drawn; a picture
/// without the world (a menu) takes COLOR alone.
#[test]
fn black_level_takes_the_laid_grey_back_to_black() {
    let mut r = renderer();
    let mut plain_r = renderer();
    let plain = wgpu::TextureFormat::Rgba8Unorm;
    let (w, h) = (64, 48);
    // A grey and a coloured shape behind the Brightness Level's grey (Level 3: the game's 28, shown as 24).
    let canvas = |grey: u8| {
        let mut canvas = Canvas::new(Screen { width: 320, height: 224 });
        canvas.add(fill(30, Blend::Opaque, rect(0, 0, 160, 224), Rgb { r: 64, g: 64, b: 64 }));
        canvas.add(fill(30, Blend::Opaque, rect(160, 0, 160, 224), Rgb { r: 200, g: 96, b: 40 }));
        if grey > 0 {
            canvas.add(shaded(18, Blend::Add, true, Rgb { r: grey, g: grey, b: grey }));
        }
        canvas
    };
    let (grey_at, colour_at) = ((16, 24), (48, 24));
    let colours = gpu::black_level::COLOUR_BY_LEVEL.map(f64::from);
    let mut dark = frame(vec![]);
    dark.environment.brightness = 28.0 / 255.0;
    let before = draw(&mut plain_r, &dark, Some(&canvas(28)), w, h, plain);
    let (g, c) = (before.rgb(grey_at.0, grey_at.1), before.rgb(colour_at.0, colour_at.1));
    assert_eq!(g, [byte(64.0 + 24.0); 3], "Off: as the game draws it");
    r.set_black_level(gpu::BlackLevel::default());
    r.set_brightness_level(3);
    let d = draw(&mut r, &dark, Some(&canvas(28)), w, h, plain);
    d.save("black-level-dark");
    assert_eq!(d.rgb(grey_at.0, grey_at.1), version_1_black_level(g, [0.0; 3], 24.0, colours[3]), "a dark place's grey");
    assert_eq!(d.rgb(colour_at.0, colour_at.1), version_1_black_level(c, [0.0; 3], 24.0, colours[3]), "a coloured pixel");
    assert_eq!(d.rgb(grey_at.0, grey_at.1), [73.0; 3], "the grey taken away: (90 - 24) x 255 / 231");
    // Level 6: its grey (52, shown as 49) and its COLOR.
    dark.environment.brightness = 52.0 / 255.0;
    r.set_brightness_level(6);
    let g6 = draw(&mut plain_r, &dark, Some(&canvas(52)), w, h, plain).rgb(grey_at.0, grey_at.1);
    let d6 = draw(&mut r, &dark, Some(&canvas(52)), w, h, plain).rgb(grey_at.0, grey_at.1);
    assert_eq!(d6, version_1_black_level(g6, [0.0; 3], 49.0, colours[6]), "Level 6");
    // A lit place: no grey laid, the world drawn: the fixed amount; the sky, all fog, keeps its fog and takes COLOR alone.
    let mut lit = frame(vec![]);
    lit.environment.fog = street_fog();
    lit.streets = true;
    r.set_brightness_level(3);
    let amount = f64::from(gpu::black_level::LIT_AMOUNT);
    let off = draw(&mut plain_r, &lit, Some(&canvas(0)), w, h, plain).rgb(grey_at.0, grey_at.1);
    let on = draw(&mut r, &lit, Some(&canvas(0)), w, h, plain).rgb(grey_at.0, grey_at.1);
    assert_eq!(on, version_1_black_level(off, [0.0; 3], amount, colours[3]), "a lit place's grey");
    let sky = draw(&mut plain_r, &lit, None, w, h, plain).rgb(32, 24);
    let fog_kept = draw(&mut r, &lit, None, w, h, plain).rgb(32, 24);
    assert_eq!(fog_kept, version_1_black_level(sky, sky, amount, colours[3]), "the fog left as drawn");
    assert_ne!(fog_kept, version_1_black_level(sky, [0.0; 3], amount, colours[3]));
    // Indoors (a lit place not one of the streets, its fog on: the café) the fog loses the grey as the rest does.
    lit.streets = false;
    let indoors = draw(&mut r, &lit, None, w, h, plain).rgb(32, 24);
    assert_eq!(indoors, version_1_black_level(sky, [0.0; 3], amount, colours[3]), "indoors the fog is not kept");
    // A menu (no world): COLOR alone.
    let mut menu = frame(vec![]);
    menu.screen_effects = false;
    let off = draw(&mut plain_r, &menu, Some(&canvas(0)), w, h, plain).rgb(colour_at.0, colour_at.1);
    let on = draw(&mut r, &menu, Some(&canvas(0)), w, h, plain).rgb(colour_at.0, colour_at.1);
    assert_eq!(on, version_1_black_level(off, [0.0; 3], 0.0, colours[3]), "a menu: COLOR alone");
    assert_ne!(on, off);
    // Off again: as the game draws it.
    r.set_black_level(gpu::BlackLevel::OFF);
    assert_eq!(draw(&mut r, &dark, Some(&canvas(52)), w, h, plain).rgb(grey_at.0, grey_at.1), g6);
}

/// A street the game darkens one value of its grey at a time (the opening's second alley): the lit place's amount and
/// its fog left as drawn give way as it darkens, never at once at the grey's first value; and the game's fade into a
/// load (the last picture shown again) keeps the fog of the picture it shows, so Black Level stays as it was.
#[test]
fn black_level_gives_way_in_a_darkening_street_and_holds_through_its_fade() {
    use engine::scene::Blur;
    let mut r = renderer();
    let mut plain_r = renderer();
    let plain = wgpu::TextureFormat::Rgba8Unorm;
    let (w, h) = (64, 48);
    // A grey shape over the left half (the 2D clears the fog under it); the right half the sky, all fog.
    let canvas = |grey: u8| {
        let mut canvas = Canvas::new(Screen { width: 320, height: 224 });
        canvas.add(fill(30, Blend::Opaque, rect(0, 0, 160, 224), Rgb { r: 64, g: 64, b: 64 }));
        if grey > 0 {
            canvas.add(shaded(18, Blend::Add, true, Rgb { r: grey, g: grey, b: grey }));
        }
        canvas
    };
    let (grey_at, sky_at) = ((16, 24), (48, 24));
    let colours = gpu::black_level::COLOUR_BY_LEVEL.map(f64::from);
    let amount = f64::from(gpu::black_level::LIT_AMOUNT);
    r.set_black_level(gpu::BlackLevel::default());
    r.set_brightness_level(3);
    plain_r.set_brightness_level(3);
    let mut street = frame(vec![]);
    street.environment.fog = street_fog();
    street.streets = true;
    // The grey's first value (1 of Level 3's 28: the screen shows none of it): all but a 28th of the lit place.
    street.environment.brightness = 1.0 / 255.0;
    let off = draw(&mut plain_r, &street, Some(&canvas(1)), w, h, plain);
    let (g, sky) = (off.rgb(grey_at.0, grey_at.1), off.rgb(sky_at.0, sky_at.1));
    let first = draw(&mut r, &street, Some(&canvas(1)), w, h, plain);
    let lit = 27.0 / 28.0;
    assert_eq!(first.rgb(grey_at.0, grey_at.1), version_1_black_level(g, [0.0; 3], amount * lit, colours[3]), "the grey's first value");
    let kept = version_1_black_level(sky, sky, amount * lit, colours[3]);
    let not_kept = version_1_black_level(sky, [0.0; 3], amount * lit, colours[3]);
    let mixed: [f32; 3] = std::array::from_fn(|k| (not_kept[k] + (kept[k] - not_kept[k]) * lit as f32).round());
    assert_eq!(first.rgb(sky_at.0, sky_at.1), mixed, "the sky: the fog left as drawn but a 28th");
    assert!((first.rgb(sky_at.0, sky_at.1)[0] - kept[0]).abs() <= 1.0, "the sky does not step at the grey's first value");
    // Half the Level's grey (14, shown as 10): the game's grey whole, half the lit place's amount, half the fog kept.
    street.environment.brightness = 14.0 / 255.0;
    let off = draw(&mut plain_r, &street, Some(&canvas(14)), w, h, plain).rgb(grey_at.0, grey_at.1);
    let half = draw(&mut r, &street, Some(&canvas(14)), w, h, plain);
    assert_eq!(half.rgb(grey_at.0, grey_at.1), version_1_black_level(off, [0.0; 3], 10.0 + amount / 2.0, colours[3]), "half dark");
    // The fade into a load: the picture last shown again, no world of its own, as it was.
    street.environment.brightness = 0.0;
    street.clock.step = 20;
    let shown = draw(&mut r, &street, Some(&canvas(0)), w, h, plain);
    let empty = Canvas::new(Screen { width: 320, height: 224 });
    let mut fade = Frame { blur: Some(Blur { level: 128 }), ..Frame::default() };
    fade.clock.step = 21;
    let faded = draw(&mut r, &fade, Some(&empty), w, h, plain);
    assert_eq!(faded.rgb(grey_at.0, grey_at.1), shown.rgb(grey_at.0, grey_at.1), "its fog as it was: Black Level's amount kept");
}

/// A vision's softened picture (`Frame::softened`), the game's own: the 3D picture laid back over itself one of the
/// game's pixels each way, so an edge spreads over that pixel to each side and no farther; without it the edge is hard.
#[test]
fn the_game_softens_its_picture_when_it_asks() {
    let mut r = with_colours();
    let s = coloured_square(&mut r, "red", 1.0);
    let mut f = frame(vec![model(1, &s, at(1.0, 0.0, 4.0))]);
    // 640 across: one of the game's 320 pixels is 2 of these. The square's left edge is on the middle column.
    let (w, h) = (640, 480);
    let hard = draw(&mut r, &f, None, w, h, SRGB);
    assert_eq!((hard.rgb(319, 240), hard.rgb(320, 240)), (BLACK, RED));
    f.softened = true;
    let soft = draw(&mut r, &f, None, w, h, SRGB);
    soft.save("softened");
    let red = |x: u32| soft.rgb(x, 240)[0];
    assert_eq!((red(317), red(322)), (0.0, 255.0), "untouched past one of the game's pixels from the edge");
    // Within it: a quarter from the far side of the edge, or three quarters (the two beside and one above or below).
    assert!((red(318) - 64.0).abs() <= 1.0 && (red(319) - 64.0).abs() <= 1.0, "{} {}", red(318), red(319));
    assert!((red(320) - 191.0).abs() <= 1.0 && (red(321) - 191.0).abs() <= 1.0, "{} {}", red(320), red(321));
}

/// With Widescreen the softened picture is as soft as without it: its pixel is the game's screen's, the 4:3's (3 of a
/// 648 line picture's), not a 320th of the wider picture (4 of a 16:9 one's), so the picture's middle stays the same.
#[test]
fn a_wide_picture_is_softened_as_the_games_own_screen() {
    let mut r = with_colours();
    let s = coloured_square(&mut r, "red", 1.0);
    let f = Frame { softened: true, ..frame(vec![model(1, &s, at(1.0, 0.0, 4.0))]) };
    let (w, h) = (1152, 648);
    let off = draw(&mut r, &f, None, w, h, SRGB);
    r.set_picture(engine::picture::Picture { widescreen: engine::picture::Widescreen::On, ..engine::picture::Picture::PLAIN });
    let on = draw(&mut r, &f, None, w, h, SRGB);
    let reds = |d: &Drawn| (w / 2 - 6..w / 2 + 6).map(|x| d.rgb(x, h / 2)[0]).collect::<Vec<_>>();
    assert_eq!(reds(&on), reds(&off));
    // (The spread is there: three pixels each side of the edge on the middle column.)
    assert!(reds(&off)[2] == 0.0 && reds(&off)[3] > 0.0 && reds(&off)[8] < 255.0 && reds(&off)[9] == 255.0, "{:?}", reds(&off));
}

// ---- The item view (E3) ----

/// An item view with its camera 40 m back from its origin (as the game's), showing `shown`, lit by a quarter-bright
/// ambient light; the screen and projection the game's.
fn item_view(shown: Vec<Shown>, screen: [f32; 2], distance: f32, layer: u16) -> ItemView {
    let camera = Camera { world: at(0.0, 0.0, -40.0), distance, screen, cut: false };
    ItemView { camera, ambient: 0.25, shown, layer, drawn_as: Vec::new() }
}

fn shown_thing(id: u64, mesh: &str, world: Transform, lights: Vec<ItemLight>) -> Shown {
    Shown { id: Id(id), mesh: MeshName::new(mesh), world, lights, see_through: false }
}

/// The item view lies between the 2D layers, over the world whatever the world's depth, with its own camera and light:
/// over the canvas's layer and those behind, under those in front; a square 4 m before its camera, lit by the ambient
/// light and a light along its look (a half: three quarters of the texel), turned away from a light along x (nothing
/// added).
#[test]
fn the_item_view_lies_between_the_2d_layers_with_its_own_camera_and_light() {
    let mut r = with_colours();
    let wall = coloured_square(&mut r, "green", 50.0);
    let item = coloured_square(&mut r, "white", 0.5);
    let along = ItemLight { direction: [0.0, 0.0, 1.0], colour: [0.5; 3] };
    let across = ItemLight { direction: [1.0, 0.0, 0.0], colour: [1.0; 3] };
    let mut f = frame(vec![model(1, &wall, at(0.0, 0.0, 1.0))]);
    f.item_view = Some(item_view(vec![shown_thing(1, &item, at(0.0, 0.0, -36.0), vec![along, across])], [320.0, 224.0], 224.0, 16));
    let mut canvas = Canvas::new(Screen { width: 320, height: 224 });
    // Behind the item view (its layer): red on the left half; in front (layer 15): blue on the top left quarter.
    canvas.add(fill(16, Blend::Opaque, rect(0, 0, 160, 224), Rgb { r: 255, g: 0, b: 0 }));
    canvas.add(fill(15, Blend::Opaque, rect(0, 0, 160, 112), Rgb { r: 0, g: 0, b: 255 }));
    let (w, h) = (64, 48);
    {
        let look = "the game's";
        let d = draw(&mut r, &f, Some(&canvas), w, h, SRGB);
        d.save("item-view");
        // Three quarters of white: the corner's colour 96 of 128, the white texel times it 186, at its 5 bits 184.
        let lit = byte(184.0);
        // 1 m at 4 m is 56 of the 224 lines: 12 of 48 pixels round the middle.
        assert!(close(d.rgb(34, 27), [lit; 3], 1.0), "{look:?}: the item over the world, lit: {:?}", d.rgb(34, 27));
        assert!(close(d.rgb(29, 27), [lit; 3], 1.0), "{look:?}: over the 2D behind it: {:?}", d.rgb(29, 27));
        assert_eq!(d.rgb(29, 20), BLUE, "{look:?}: under the 2D in front");
        assert_eq!(d.rgb(4, 40), RED, "{look:?}: the 2D behind where it shows nothing");
        assert_eq!(d.rgb(60, 40), GREEN, "{look:?}: the world where it shows nothing");
    }
    // Onto a floating-point output (the window's).
    let d = draw(&mut r, &f, Some(&canvas), w, h, FLOAT);
    let lit = in_light(184.0);
    assert!(close(d.rgb(34, 27), [lit; 3], 0.01) && close(d.rgb(29, 27), [lit; 3], 0.01), "{:?}", d.rgb(34, 27));
    assert!(close(d.rgb(29, 20), [0.0, 0.0, 1.0], 0.01) && close(d.rgb(4, 40), [1.0, 0.0, 0.0], 0.01));
}

/// On the inventory's 320x448 screen a square shows square on the 4:3 picture (the game's aspect for that screen), as
/// big as the game's projection of 1000 makes it: 1 m at 40 m is 25 of its 320 across.
#[test]
fn the_item_view_on_a_tall_screen_keeps_squares_square() {
    let mut r = with_colours();
    let item = coloured_square(&mut r, "white", 0.5);
    let mut f = Frame::default();
    let light = ItemLight { direction: [0.0, 0.0, 1.0], colour: [0.75; 3] };
    f.item_view = Some(item_view(vec![shown_thing(1, &item, Transform::IDENTITY, vec![light])], [320.0, 448.0], 1000.0, 0));
    let canvas = Canvas::new(Screen { width: 320, height: 448 });
    let (w, h) = (640, 480);
    let d = draw(&mut r, &f, Some(&canvas), w, h, SRGB);
    d.save("item-view-tall");
    let lit = |x: u32, y: u32| d.rgb(x, y)[0] > 128.0;
    let across = (0..w).filter(|&x| lit(x, h / 2)).count() as f32;
    let down = (0..h).filter(|&y| lit(w / 2, y)).count() as f32;
    assert!((across - 50.0).abs() <= 1.0 && (down - 50.0).abs() <= 1.0, "{across} x {down}");
}

/// At Resolution Original a screen of the console's 480-line mode is drawn as 480p (engine::picture `square_screen`;
/// the owner, Nov 22): the 3D laid into the item screen's 320 x 448 on 640 x 448 square pixels, Steady 3D's corners on
/// whole ones of them, while the disc's 2D keeps its own pixels, each two of the picture's across. Laid 640 wide hard
/// (Fill Hard), each of the picture's columns is one of the output's: the item's edge on an odd column is the 3D
/// finer than the 2D's 320, a 2D column two of the output's.
#[test]
fn the_3d_in_a_480_line_screen_is_drawn_on_480p_square_pixels_at_original() {
    use engine::picture::Steady;
    use gpu::picture::{Picture, Resolution, Scale};
    let mut r = with_colours();
    let item = coloured_square(&mut r, "white", 0.5);
    let light = ItemLight { direction: [0.0, 0.0, 1.0], colour: [0.75; 3] };
    let (w, h) = (640, 480);
    let mut canvas = Canvas::new(Screen { width: 320, height: 448 });
    canvas.add(fill(1, Blend::Opaque, rect(100, 0, 1, 448), Rgb { r: 0, g: 0, b: 255 }));
    // The square's left edge `x` of the 640 columns across (1 m at 40 m is 25 of the screen's 320, 50 of 640).
    let lit = |r: &mut Renderer, x: f32, steady: Steady| {
        let at_x = (x / 2.0 - 160.0 + 12.5) * 40.0 / 1000.0;
        let mut f = Frame::default();
        f.item_view = Some(item_view(vec![shown_thing(1, &item, at(at_x, 0.0, 0.0), vec![light])], [320.0, 448.0], 1000.0, 0));
        r.set_picture(Picture { resolution: Resolution::Times(1), scale: Scale::FillHard, steady, ..Picture::PLAIN });
        let d = draw(r, &f, Some(&canvas), w, h, SRGB);
        d.save(&format!("item-view-480p-{x}"));
        let row: Vec<u32> = (0..w).filter(|&x| d.rgb(x, h / 2)[0] > 128.0).collect();
        let blue: Vec<u32> = (0..w).filter(|&x| d.rgb(x, h / 2) == BLUE).collect();
        (row.first().copied(), row.len(), blue)
    };
    // Its corners exact (Steady 3D On): the edge at 295.3 lights column 295 on; on the 2D's 320 it would be 296.
    let (first, across, blue) = lit(&mut r, 295.3, Steady::On);
    assert_eq!((first, across), (Some(295), 50), "the 3D on 640 columns");
    assert_eq!(blue, vec![200, 201], "the 2D's column 100: two of the picture's");
    // The console's corners (Steady 3D Off) on the nearest middle of the 640's pixels: the edge at 296.3 on 296.5, the
    // column 296 on; on the 320's it would lie on 297.
    assert_eq!(lit(&mut r, 296.3, Steady::Off).0, Some(296), "Steady 3D's corners on the 640's pixels");
}

/// The 3D, the sky, the 2D (the Brightness Level's grey among it) and the item view cover the same pixels, each drawn alone: the
/// game's screen in whole pixels (`camera::fitted`) and nothing outside it, whatever the output's size (the owner's
/// full screen among them, where the exact 4:3 runs from 202.67 to 2821.33 and the 3D once took a column more each
/// side than the 2D; tall windows, and sizes whose bars are an odd number of pixels in all). So an event's black bar
/// over a lit wall leaves no lit pixel on its rows, and the item view's things stand in the middle of the 2D's screen
/// to the pixel (once half a pixel off it where the bars were odd).
#[test]
fn every_layer_covers_the_same_pixels_at_every_size() {
    let mut r = with_colours();
    let wall = coloured_square(&mut r, "red", 50.0);
    let walled = frame(vec![model(1, &wall, at(0.0, 0.0, 5.0))]);
    let item_frame = |item: &str| {
        let shown = vec![shown_thing(1, item, at(0.0, 0.0, -36.0), vec![])];
        Frame { item_view: Some(item_view(shown, [320.0, 224.0], 224.0, 0)), ..Frame::default() }
    };
    let (whole, small) = (coloured_square(&mut r, "white", 50.0), coloured_square(&mut r, "white", 0.3));
    let (filling, middle) = (item_frame(&whole), item_frame(&small));
    let none = Canvas::new(Screen { width: 320, height: 224 });
    let mut sky = frame(vec![]);
    sky.environment.fog = street_fog();
    let mut filled = Canvas::new(Screen { width: 320, height: 224 });
    filled.add(fill(0, Blend::Opaque, rect(0, 0, 320, 224), Rgb { r: 0, g: 0, b: 255 }));
    let mut bar = Canvas::new(Screen { width: 320, height: 224 });
    bar.add(fill(0, Blend::Opaque, rect(0, 0, 320, 16), Rgb::default()));
    for (w, h) in [(960u32, 720u32), (3024, 1964), (100, 71), (101, 70), (101, 75), (71, 100), (75, 101), (1512, 982), (1081, 1920)] {
        let a = camera::fitted(w, h);
        let (x0, y0, x1, y1) = (a.x as u32, a.y as u32, (a.x + a.width) as u32, (a.y + a.height) as u32);
        let layers = [
            ("the 3D", &walled, None),
            ("the sky", &sky, None),
            ("the 2D", &frame(vec![]), Some(&filled)),
            ("the item view", &filling, Some(&none)),
        ];
        for (name, f, canvas) in layers {
            let d = draw(&mut r, f, canvas, w, h, SRGB);
            let wrong = (0..h)
                .flat_map(|y| (0..w).map(move |x| (x, y)))
                .find(|&(x, y)| (d.rgb(x, y) != BLACK) != (x >= x0 && x < x1 && y >= y0 && y < y1));
            assert_eq!(wrong, None, "{name} at {w}x{h}: the area is {a:?}");
        }
        // The bar: the canvas's top 16 lines of 224, over the wall.
        let d = draw(&mut r, &walled, Some(&bar), w, h, SRGB);
        let lines = y0 + (a.height as u32 * 16 / 224).saturating_sub(1);
        let lit = (y0..lines).flat_map(|y| (0..w).map(move |x| (x, y))).find(|&(x, y)| d.rgb(x, y) != BLACK);
        assert_eq!(lit, None, "the bar at {w}x{h}: the area is {a:?}");
        assert_eq!((d.rgb(x0, y1 - 1), d.rgb(x1 - 1, y1 - 1)), (RED, RED), "the wall under it, to the area's corners");
        // A small thing in the item view's middle: as far from the screen's left edge as from its right, and from its
        // top as from its bottom.
        let d = draw(&mut r, &middle, Some(&none), w, h, SRGB);
        let lit = |x: u32, y: u32| d.rgb(x, y) != BLACK;
        let (mid_x, mid_y) = ((x0 + x1) / 2, (y0 + y1) / 2);
        let across: Vec<u32> = (0..w).filter(|&x| lit(x, mid_y)).collect();
        let down: Vec<u32> = (0..h).filter(|&y| lit(mid_x, y)).collect();
        let (l, rt, t, b) = (across[0], across[across.len() - 1] + 1, down[0], down[down.len() - 1] + 1);
        assert_eq!((l - x0, t - y0), (x1 - rt, y1 - b), "the item view's middle at {w}x{h}: {l}..{rt} x {t}..{b} in {a:?}");
    }
}

/// The smooth base (`Picture::smooth`; docs/notes/smooth-base.md): a floor going into the fog keeps its slope's fractions
/// (its pixels between the screen's bytes, where the game's whole values put each on one), the 2D drawn over it is as
/// before, and the original's dither takes nothing of it.
#[test]
fn the_smooth_base_keeps_a_slopes_fractions_and_nothing_else() {
    use gpu::picture::{ColorLook, Picture};
    let mut r = with_colours();
    add_picture(&mut r, "pictures3d/white-marked", &see_through(255, 255, 255));
    // A shaded floor, as the game's rooms are (the shapes it dithers: a shape it does not keeps the console's 5 bits).
    let mut m = square_mesh("white-marked", [[-2.0, 0.5, 4.5], [2.0, 0.5, 4.5], [-2.0, 0.5, 1.0], [2.0, 0.5, 1.0]], [0.0, -1.0, 0.0]);
    m.materials[0].dither = true;
    let floor = "meshes/floor".to_string();
    add_mesh(&mut r, &floor, &m);
    let mut f = frame(vec![model(1, &floor, at(0.0, 0.0, 0.0))]);
    f.environment.fog = street_fog();
    let mut corner = Canvas::new(Screen { width: 320, height: 224 });
    corner.add(fill(0, Blend::Opaque, rect(0, 200, 40, 24), Rgb { r: 90, g: 60, b: 30 }));
    let (w, h) = (128, 96);
    let shot = |r: &mut Renderer, p: Picture| {
        r.set_picture(p);
        draw(r, &f, Some(&corner), w, h, FLOAT)
    };
    // How many of the floor's pixels down the middle lie between two of the screen's bytes (more than the half floats
    // the output holds them in can miss).
    let between = |d: &Drawn| {
        (h / 2..h).filter(|&y| d.rgb(w / 2, y).iter().any(|&l| ((encode(l) * 255.0) - (encode(l) * 255.0).round()).abs() > 0.15)).count()
    };
    let whole = shot(&mut r, Picture::PLAIN);
    let smooth = shot(&mut r, Picture { smooth: true, ..Picture::PLAIN });
    smooth.save("smooth-base");
    assert_eq!(between(&whole), 0, "the game's whole values: each pixel one of the screen's bytes");
    assert!(between(&smooth) > (h / 2) as usize / 2, "the slope kept between the bytes: {} of {}", between(&smooth), h / 2);
    assert_eq!(smooth.rgb(2, h - 2), whole.rgb(2, h - 2), "the 2D drawn over it as before");
    let mut original = Picture::PLAIN;
    original.set_color_look(ColorLook::OriginalDither);
    let a = shot(&mut r, original);
    let b = shot(&mut r, Picture { smooth: true, ..original });
    assert!(a.bytes == b.bytes, "the original's dither takes nothing of the smooth base");
}

/// The jitter (gpu::picture): a write the game dithers takes the console's own dither at full strength and colour (its
/// value plus the 4x4 dot at the game's pixel, cut to the 5-bit step); a write it does not dither, and the 2D's fill,
/// are as before; with the jitter off, Full Color as before. The dots sit on the game's own grid, 320 across the 4:3 and
/// 224 down: at 224 lines (the 4:3 298 wide, from column 0) each line is one of the game's and each column 320/298 of
/// them (`column`).
#[test]
fn the_jitter_lays_the_consoles_dither_only_where_the_game_dithers() {
    use gpu::picture::{Dots, Jitter, Picture};
    const DOTS: [[i32; 4]; 4] = [[-4, 0, -3, 1], [2, -2, 3, -1], [-3, 1, -4, 0], [3, -1, 2, -2]];
    // The game's column at the middle of pixel x of a 4:3 `across` pixels wide from column 0.
    let column = |x: u32, across: f32| ((x as f32 + 0.5) * 320.0 / across) as usize;
    let mut r = renderer();
    let c5 = [3, 17, 29];
    // Shade 96: the game's values 18, 102, 174.
    let dithered = five_bit_square(&mut r, "jitter-dithered", c5, true, 96, 50.0);
    let plain = five_bit_square(&mut r, "jitter-plain", c5, false, 96, 50.0);
    let eight = wgpu::TextureFormat::Rgba8Unorm;
    let (w, h) = (299, 224);
    let full = Jitter { on: true, strength: 100, colour: 100, grain: 100, dots: Dots::Grid, kind: gpu::picture::Kind::Jitter, steps: 256 };
    r.set_picture(Picture { jitter: full, ..Picture::PLAIN });
    let d = draw(&mut r, &frame(vec![model(1, &dithered, at(0.0, 0.0, 5.0))]), None, w, h, eight);
    for y in 100..108u32 {
        for x in 100..108u32 {
            let dot = DOTS[(y & 3) as usize][column(x, 298.0) & 3];
            let want = [18, 102, 174].map(|v: i32| byte((((v + dot) >> 3).clamp(0, 31) * 8) as f32));
            assert_eq!(d.rgb(x, y), want, "the console's dot at ({x}, {y})");
        }
    }
    let d = draw(&mut r, &frame(vec![model(1, &plain, at(0.0, 0.0, 5.0))]), None, w, h, eight);
    assert_eq!(d.rgb(101, 102), [16.0, 96.0, 168.0].map(byte), "not dithered by the game: its 5 bits, no dots");
    // Half strength, no colour: Full Color moved half of each dot's grey.
    r.set_picture(Picture { jitter: Jitter { strength: 50, colour: 0, ..full }, ..Picture::PLAIN });
    let d = draw(&mut r, &frame(vec![model(1, &dithered, at(0.0, 0.0, 5.0))]), None, w, h, eight);
    let (x, y) = (100u32, 101u32);
    let dot = DOTS[(y & 3) as usize][column(x, 298.0) & 3];
    let dots = [18, 102, 174].map(|v: i32| (((v + dot) >> 3).clamp(0, 31) * 8 - (v - 4)) as f32);
    let grey = 0.299 * dots[0] + 0.587 * dots[1] + 0.114 * dots[2];
    let want = [18.0f32, 102.0, 174.0].map(|v| byte((v - 4.0 + 0.5 * grey).round().clamp(0.0, 248.0)));
    assert_eq!(d.rgb(x, y), want);
    // Off: Full Color, one colour at every pixel.
    r.set_picture(Picture::PLAIN);
    let d = draw(&mut r, &frame(vec![model(1, &dithered, at(0.0, 0.0, 5.0))]), None, w, h, eight);
    assert_eq!(d.rgb(100, 100), [14.0, 98.0, 170.0].map(byte));
    assert!((96..112).all(|y| (96..112).all(|x| d.rgb(x, y) == d.rgb(100, 100))));
    // The grain follows the game's pixels: at 448 lines (the 4:3 597 wide) each of the console's dots is two lines tall
    // and 597/320 columns wide.
    r.set_picture(Picture { jitter: full, ..Picture::PLAIN });
    let d = draw(&mut r, &frame(vec![model(1, &dithered, at(0.0, 0.0, 5.0))]), None, 598, 448, eight);
    for (x, y) in [(200u32, 200u32), (201, 201), (202, 203), (205, 206)] {
        let dot = DOTS[((y / 2) & 3) as usize][column(x, 597.0) & 3];
        let want = [18, 102, 174].map(|v: i32| byte((((v + dot) >> 3).clamp(0, 31) * 8) as f32));
        assert_eq!(d.rgb(x, y), want, "the console's dot at ({x}, {y}), two lines to the game's");
    }
    // Drawn at Resolution 2x (the game's 320 x 224 twice: 640 x 448), laid on 1280 x 960 by Sharpest (each of the
    // picture's pixels 2 x 2, from (0, 32)): each of the console's dots 2 x 2 of the picture's pixels, 4 x 4 on the
    // screen, on the game's own grid.
    r.set_picture(Picture { jitter: full, resolution: gpu::picture::Resolution::Times(2), scale: gpu::picture::Scale::Sharpest, ..Picture::PLAIN });
    let d = draw(&mut r, &frame(vec![model(1, &dithered, at(0.0, 0.0, 5.0))]), None, 1280, 960, eight);
    for y in 400..432u32 {
        for x in 600..632u32 {
            let (gx, gy) = (x / 4, (y - 32) / 4);
            let dot = DOTS[(gy & 3) as usize][(gx & 3) as usize];
            let want = [18, 102, 174].map(|v: i32| byte((((v + dot) >> 3).clamp(0, 31) * 8) as f32));
            assert_eq!(d.rgb(x, y), want, "the console's dot of the game's pixel ({gx}, {gy}) at ({x}, {y})");
        }
    }
    // The dots placed otherwise (`Dots`), the same 2x: whole, on one colour, the same dots as on the game's grid; on
    // each drawn pixel, each of the picture's pixels (2 x 2 on the screen) its own dot.
    let two = |dots| Picture { jitter: Jitter { dots, ..full }, resolution: gpu::picture::Resolution::Times(2), scale: gpu::picture::Scale::Sharpest, ..Picture::PLAIN };
    r.set_picture(two(Dots::Whole));
    let whole = draw(&mut r, &frame(vec![model(1, &dithered, at(0.0, 0.0, 5.0))]), None, 1280, 960, eight);
    r.set_picture(two(Dots::Pixel));
    let pixel = draw(&mut r, &frame(vec![model(1, &dithered, at(0.0, 0.0, 5.0))]), None, 1280, 960, eight);
    for y in 400..432u32 {
        for x in 600..632u32 {
            assert_eq!(whole.rgb(x, y), d.rgb(x, y), "dots whole on one colour: the game's grid's at ({x}, {y})");
            let (px, py) = (x / 2, (y - 32) / 2);
            let dot = DOTS[(py & 3) as usize][(px & 3) as usize];
            let want = [18, 102, 174].map(|v: i32| byte((((v + dot) >> 3).clamp(0, 31) * 8) as f32));
            assert_eq!(pixel.rgb(x, y), want, "the dot of the drawn pixel ({px}, {py}) at ({x}, {y})");
        }
    }
    // On a screen the game set to 448 lines (its menus, maps, item screen) the dots sit on that screen's pixels: at
    // native on 448 lines (the 4:3 597 wide) each is one line tall and 597/320 columns wide.
    r.set_picture(Picture { jitter: full, ..Picture::PLAIN });
    let menu = Canvas::new(Screen { width: 320, height: 448 });
    let d = draw(&mut r, &frame(vec![model(1, &dithered, at(0.0, 0.0, 5.0))]), Some(&menu), 598, 448, eight);
    for (x, y) in [(200u32, 200u32), (201, 201), (202, 203), (205, 206), (207, 207)] {
        let dot = DOTS[(y & 3) as usize][column(x, 597.0) & 3];
        let want = [18, 102, 174].map(|v: i32| byte((((v + dot) >> 3).clamp(0, 31) * 8) as f32));
        assert_eq!(d.rgb(x, y), want, "the console's dot at ({x}, {y}) of a 448-line screen");
    }
}

/// Fine Jitter (gpu::picture `Kind::Fine`; docs/notes/fine-jitter.md): the jitter's rule on finer steps. At 32 steps on
/// the game's whole values it is today's jitter, pixel for pixel; at 64 the same dots cut to a step of 4, half as
/// strong; at 256 a whole value sits on its step, so there is no dot; a write the game does not dither takes none; and
/// on a smooth slope it is as bright as Full Color.
#[test]
fn fine_jitter_is_the_jitters_rule_on_finer_steps() {
    use gpu::picture::{Dots, Jitter, Kind, Picture};
    const DOTS: [[i32; 4]; 4] = [[-4, 0, -3, 1], [2, -2, 3, -1], [-3, 1, -4, 0], [3, -1, 2, -2]];
    let column = |x: u32, across: f32| ((x as f32 + 0.5) * 320.0 / across) as usize;
    let mut r = renderer();
    let dithered = five_bit_square(&mut r, "fine-dithered", [3, 17, 29], true, 96, 50.0);
    let plain = five_bit_square(&mut r, "fine-plain", [3, 17, 29], false, 96, 50.0);
    let eight = wgpu::TextureFormat::Rgba8Unorm;
    let (w, h) = (299, 224);
    let today = Jitter { on: true, strength: 100, colour: 100, grain: 100, dots: Dots::Grid, kind: Kind::Jitter, steps: 256 };
    let fine = |steps, j: Jitter| Jitter { kind: Kind::Fine, steps, ..j };
    let shot = |r: &mut Renderer, jitter: Jitter, mesh: &str| {
        r.set_picture(Picture { jitter, ..Picture::PLAIN });
        draw(r, &frame(vec![model(1, mesh, at(0.0, 0.0, 5.0))]), None, w, h, eight)
    };
    let his = Jitter { strength: 36, colour: 39, ..today };
    for j in [today, his] {
        assert!(shot(&mut r, j, &dithered).bytes == shot(&mut r, fine(32, j), &dithered).bytes, "32 steps: today's jitter ({}%)", j.strength);
    }
    // 64 steps: the game's values 18, 102, 174, laid 14, 98, 170 (each 2 into a step of 4), cut by the dot.
    let d = shot(&mut r, fine(64, today), &dithered);
    for y in 100..108u32 {
        for x in 100..108u32 {
            let dot = DOTS[(y & 3) as usize][column(x, 298.0) & 3] as f32;
            let want = [14.0f32, 98.0, 170.0].map(|v| byte(((v + (dot + 4.5) * 0.5) / 4.0).floor() * 4.0));
            assert_eq!(d.rgb(x, y), want, "the dot on the step of 4 at ({x}, {y})");
        }
    }
    let off = shot(&mut r, Jitter { on: false, ..today }, &dithered);
    assert!(shot(&mut r, fine(256, today), &dithered).bytes == off.bytes, "256 steps on whole values: no dot");
    let plain_off = shot(&mut r, Jitter { on: false, ..today }, &plain);
    assert!(shot(&mut r, fine(64, today), &plain).bytes == plain_off.bytes, "a write the game does not dither: no dot");
    // On a smooth slope (a floor into the fog, Smooth on): as bright as Full Color over the floor, its dots there.
    let mut r = with_colours();
    add_picture(&mut r, "pictures3d/white-marked", &see_through(255, 255, 255));
    let mut m = square_mesh("white-marked", [[-2.0, 0.5, 4.5], [2.0, 0.5, 4.5], [-2.0, 0.5, 1.0], [2.0, 0.5, 1.0]], [0.0, -1.0, 0.0]);
    m.materials[0].dither = true;
    add_mesh(&mut r, "meshes/fine-floor", &m);
    let mut f = frame(vec![model(1, "meshes/fine-floor", at(0.0, 0.0, 0.0))]);
    f.environment.fog = street_fog();
    let (w, h) = (320, 240);
    // The floor's green, as the screen's bytes (unrounded), below the middle.
    let floor = |r: &mut Renderer, jitter: Jitter| -> Vec<f32> {
        r.set_picture(Picture { jitter, smooth: true, ..Picture::PLAIN });
        let d = draw(r, &f, None, w, h, FLOAT);
        (h * 3 / 4..h - 8).flat_map(|y| (w / 4..w * 3 / 4).map(move |x| (x, y))).map(|(x, y)| encode(d.rgb(x, y)[1]) * 255.0).collect()
    };
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    let full = floor(&mut r, Jitter { on: false, ..today });
    for steps in [64, 128, 256] {
        let jittered = floor(&mut r, fine(steps, today));
        let (m, base) = (mean(&jittered), mean(&full));
        assert!((m - base).abs() < 0.25, "{steps} steps: as bright as Full Color ({m:.2} against {base:.2})");
        let dots = jittered.iter().zip(&full).filter(|(a, b)| (*a - *b).abs() > 0.2).count();
        assert!(dots > full.len() / 4, "{steps} steps: its dots on the slope ({dots} of {})", full.len());
    }
}

/// The Effects row (gpu::picture): with Original Dither, a write the game dithers of one of its light layers (here a
/// lamp's model) is the console's own value (the 4x4 dot at the game's pixel, cut to the 5-bit step) whatever the
/// jitter; with Full Color it is Full Color, never the jitter (the Color Look is the game's own drawing alone); a draw
/// that is not a light layer is as the Color Look draws it.
#[test]
fn the_effects_take_the_consoles_dither_only_on_the_games_light_layers() {
    use gpu::picture::{Dots, Effects, Jitter, Picture};
    const DOTS: [[i32; 4]; 4] = [[-4, 0, -3, 1], [2, -2, 3, -1], [-3, 1, -4, 0], [3, -1, 2, -2]];
    let mut r = renderer();
    let dithered = five_bit_square(&mut r, "effects-dithered", [3, 17, 29], true, 96, 50.0);
    let eight = wgpu::TextureFormat::Rgba8Unorm;
    let lamp = || {
        let mut m = model(1, &dithered, at(0.0, 0.0, 5.0));
        m.look.light = Some("boiler-lamps");
        m
    };
    // The game's own grid at 224 lines: each line one of the game's, each column 320/298 of them (the 4:3 298 wide).
    let console = |x: u32, y: u32| {
        let dot = DOTS[(y & 3) as usize][((x as f32 + 0.5) * 320.0 / 298.0) as usize & 3];
        [18, 102, 174].map(|v: i32| byte((((v + dot) >> 3).clamp(0, 31) * 8) as f32))
    };
    let some_jitter = Jitter { on: true, strength: 36, colour: 39, grain: 300, dots: Dots::Grid, kind: gpu::picture::Kind::Jitter, steps: 256 };
    for jitter in [Jitter { on: false, ..some_jitter }, some_jitter] {
        r.set_picture(Picture { jitter, effects: Effects::Dither, ..Picture::PLAIN });
        let d = draw(&mut r, &frame(vec![lamp()]), None, 299, 224, eight);
        for (x, y) in (100..108u32).flat_map(|y| (100..108u32).map(move |x| (x, y))) {
            assert_eq!(d.rgb(x, y), console(x, y), "the console's dot at ({x}, {y}), jitter {}", jitter.on);
        }
    }
    // Not a light layer: as the Color Look draws it (Full Color here).
    r.set_picture(Picture { effects: Effects::Dither, ..Picture::PLAIN });
    let d = draw(&mut r, &frame(vec![model(1, &dithered, at(0.0, 0.0, 5.0))]), None, 299, 224, eight);
    assert!((100..108).all(|y| (100..108).all(|x| d.rgb(x, y) == [14.0, 98.0, 170.0].map(byte))));
    // Full Color: the light layer in Full Color, with the jitter off or on; the jitter still on the rest.
    for jitter in [Jitter { on: false, ..some_jitter }, some_jitter] {
        r.set_picture(Picture { jitter, effects: Effects::Full, ..Picture::PLAIN });
        let d = draw(&mut r, &frame(vec![lamp()]), None, 299, 224, eight);
        assert!((100..108).all(|y| (100..108).all(|x| d.rgb(x, y) == [14.0, 98.0, 170.0].map(byte))), "jitter {}", jitter.on);
    }
    let full = Jitter { on: true, strength: 100, colour: 100, grain: 100, dots: Dots::Grid, kind: gpu::picture::Kind::Jitter, steps: 256 };
    r.set_picture(Picture { jitter: full, effects: Effects::Full, ..Picture::PLAIN });
    let d = draw(&mut r, &frame(vec![model(1, &dithered, at(0.0, 0.0, 5.0))]), None, 299, 224, eight);
    assert_eq!(d.rgb(100, 101), console(100, 101), "not a light layer: the jitter as before");
}

/// The effects' area is Version 1's (gpu::area): the game's pixels a light layer changed, grown 3 of them each way (on
/// the game's own grid, 320 across). A small lamp over a wall: the wall's pixels up to 3 of the game's pixels from the
/// lamp show the original's whole pixel (Original Dither) or Full Color with no jitter (Full Color); farther out the
/// Color Look's.
#[test]
fn the_effects_area_is_the_light_layers_pixels_grown_three() {
    use gpu::picture::{Dots, Effects, Jitter, Picture};
    const DOTS: [[i32; 4]; 4] = [[-4, 0, -3, 1], [2, -2, 3, -1], [-3, 1, -4, 0], [3, -1, 2, -2]];
    let mut r = renderer();
    let wall = five_bit_square(&mut r, "area-wall", [3, 17, 29], true, 96, 50.0);
    let lamp_mesh = five_bit_square(&mut r, "area-lamp", [20, 4, 4], true, 96, 0.2);
    let eight = wgpu::TextureFormat::Rgba8Unorm;
    let scene = || {
        let mut lamp = model(2, &lamp_mesh, at(0.0, 0.0, 4.0));
        lamp.look.light = Some("boiler-lamps");
        frame(vec![model(1, &wall, at(0.0, 0.0, 5.0)), lamp])
    };
    // Where the lamp is (the wall's own colour is not 120 red).
    r.set_picture(Picture::PLAIN);
    let plain = draw(&mut r, &frame(vec![model(1, &wall, at(0.0, 0.0, 5.0))]), None, 299, 224, eight);
    let with_lamp = draw(&mut r, &scene(), None, 299, 224, eight);
    let lamp: Vec<(i32, i32)> = (0..224).flat_map(|y| (0..299).map(move |x| (x, y))).filter(|&(x, y)| with_lamp.rgb(x as u32, y as u32) != plain.rgb(x as u32, y as u32)).collect();
    assert!(!lamp.is_empty() && lamp.len() < 2000, "the lamp: {} pixels", lamp.len());
    // The game's pixels: at 224 lines each line one of them, each column 320/298 of them (the 4:3 298 wide); the
    // area is counted in them, and the dots sit on them.
    let column = |x: i32| ((x as f32 + 0.5) * 320.0 / 298.0) as i32;
    let cells: Vec<(i32, i32)> = lamp.iter().map(|&(x, y)| (column(x), y)).collect();
    let reach = |x: i32, y: i32| cells.iter().map(|&(a, b)| (a - column(x)).abs().max((b - y).abs())).min().unwrap();
    let console = |x: u32, y: u32| {
        let dot = DOTS[(y & 3) as usize][column(x as i32) as usize & 3];
        [18, 102, 174].map(|v: i32| byte((((v + dot) >> 3).clamp(0, 31) * 8) as f32))
    };
    let full = [14.0, 98.0, 170.0].map(byte);
    let wall_pixels: Vec<(i32, i32)> = (60..164).flat_map(|y| (90..210).map(move |x| (x, y))).filter(|&(x, y)| reach(x, y) > 0).collect();
    // (Original Dither draws the area again; Fine and Large reach the same values with no second drawing.)
    for effects in [Effects::Dither, Effects::Fine, Effects::Large] {
        r.set_picture(Picture { effects, ..Picture::PLAIN });
        let d = draw(&mut r, &scene(), None, 299, 224, eight);
        let (mut near, mut far) = (0, 0);
        for &(x, y) in &wall_pixels {
            let got = d.rgb(x as u32, y as u32);
            match reach(x, y) {
                1..=3 => {
                    assert_eq!(got, console(x as u32, y as u32), "{effects:?}: in the area at ({x}, {y})");
                    near += 1;
                }
                _ => {
                    assert_eq!(got, full, "{effects:?}: outside the area at ({x}, {y})");
                    far += 1;
                }
            }
        }
        assert!(near > 0 && far > 0);
    }
    // Full Color with the jitter on: the area clean, the jitter outside it.
    let jitter = Jitter { on: true, strength: 100, colour: 100, grain: 100, dots: Dots::Grid, kind: gpu::picture::Kind::Jitter, steps: 256 };
    r.set_picture(Picture { jitter, effects: Effects::Full, ..Picture::PLAIN });
    let d = draw(&mut r, &scene(), None, 299, 224, eight);
    for &(x, y) in &wall_pixels {
        let want = if reach(x, y) <= 3 { full } else { console(x as u32, y as u32) };
        assert_eq!(d.rgb(x as u32, y as u32), want, "at ({x}, {y}), {} from the lamp", reach(x, y));
    }
}

/// The scene is drawn again on the effects' area alone (gpu::area `EffectsArea::gather`; the owner, Nov 22: "When I go
/// and fight against Sybil... the game runs slower there", where the whole scene was drawn twice): with Original
/// Dither and with Full Color under the jitter, the area's own picture holds the wall on the area's pixels (up to 3 of
/// the game's pixels from a small lamp) and nothing of it farther out, where it is never laid. The picture laid is
/// `the_effects_area_is_the_light_layers_pixels_grown_three`'s.
#[test]
fn the_scene_is_drawn_again_on_the_effects_area_alone() {
    use gpu::picture::{Dots, Effects, Jitter, Picture};
    let mut r = renderer();
    let wall = five_bit_square(&mut r, "again-wall", [3, 17, 29], true, 96, 50.0);
    let lamp_mesh = five_bit_square(&mut r, "again-lamp", [20, 4, 4], true, 96, 0.2);
    let eight = wgpu::TextureFormat::Rgba8Unorm;
    let (w, h) = (299u32, 224u32);
    let scene = || {
        let mut lamp = model(2, &lamp_mesh, at(0.0, 0.0, 4.0));
        lamp.look.light = Some("boiler-lamps");
        frame(vec![model(1, &wall, at(0.0, 0.0, 5.0)), lamp])
    };
    r.set_picture(Picture::PLAIN);
    let plain = draw(&mut r, &frame(vec![model(1, &wall, at(0.0, 0.0, 5.0))]), None, w, h, eight);
    let with_lamp = draw(&mut r, &scene(), None, w, h, eight);
    // The game's pixels the lamp lies in (320 across the 4:3's 298, a line each down), and how far a pixel is from them.
    let column = |x: u32| ((x as f32 + 0.5) * 320.0 / 298.0) as i32;
    let cells: Vec<(i32, i32)> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).filter(|&(x, y)| with_lamp.rgb(x, y) != plain.rgb(x, y)).map(|(x, y)| (column(x), y as i32)).collect();
    assert!(!cells.is_empty(), "the lamp drawn");
    let reach = |x: u32, y: u32| cells.iter().map(|&(a, b)| (a - column(x)).abs().max((b - y as i32).abs())).min().unwrap();
    let jitter = Jitter { on: true, strength: 100, colour: 100, grain: 100, dots: Dots::Grid, kind: gpu::picture::Kind::Jitter, steps: 256 };
    for picture in [Picture { effects: Effects::Dither, ..Picture::PLAIN }, Picture { jitter, effects: Effects::Full, ..Picture::PLAIN }] {
        r.set_picture(picture);
        draw(&mut r, &scene(), None, w, h, eight);
        let texture = r.area_texture().expect("the area drawn again");
        let again = Drawn { bytes: gpu::device::read_texture(r.gpu(), texture, FLOAT, w, h), width: w, height: h, format: FLOAT };
        let (mut on, mut off) = (0, 0);
        for (x, y) in (60..164u32).flat_map(|y| (90..210u32).map(move |x| (x, y))) {
            match reach(x, y) {
                0 => {}
                1..=3 => {
                    assert!(again.rgb(x, y)[2] > 0.0, "{:?}: the wall drawn again on the area at ({x}, {y})", picture.effects);
                    on += 1;
                }
                _ => {
                    assert_eq!(again.rgb(x, y), BLACK, "{:?}: nothing drawn again off the area at ({x}, {y})", picture.effects);
                    off += 1;
                }
            }
        }
        assert!(on > 0 && off > 0);
    }
}

/// Effects Large (the original's dither with no second drawing, each dot one of the game's pixels) on a picture
/// larger than the game's: a light layer's dots are whole. Every pixel
/// of the picture lying in one of the game's pixels takes the one write the original makes there (the layer's value at
/// that pixel's middle, the console's dot, the 5-bit cut), where the layer's own value changes across the dot; laid
/// over the Color Look's picture, which takes the original's dot there too (the effects' area), so each of the game's
/// pixels under the glow is one of the console's own values.
#[test]
fn a_light_layers_dots_are_whole_at_any_size() {
    use gpu::picture::{Effects, Picture};
    let mut r = with_colours();
    let wall = five_bit_square(&mut r, "whole-dots-wall", [3, 2, 1], true, 128, 50.0);
    let eight = wgpu::TextureFormat::Rgba8Unorm;
    // A glow whose colour runs from dark on the left to bright on the right, added over the wall.
    let colours = [[4, 4, 4], [120, 60, 30], [4, 4, 4], [120, 60, 30]];
    let mut glow = plain_item(Shape::Shaded { corners: facing(0.0, 0.0, 4.0, 1.0), places: [[0.0; 2]; 4], colours });
    glow.blend = Blend::Add;
    glow.dither = true;
    glow.light = Some("flashlight");
    let (w, h) = (1280u32, 960u32);
    let mut f = frame(vec![model(1, &wall, at(0.0, 0.0, 6.0))]);
    r.set_picture(Picture { effects: Effects::Large, ..Picture::PLAIN });
    let bare = draw(&mut r, &f, None, w, h, eight);
    f.items = vec![glow];
    let d = draw(&mut r, &f, None, w, h, eight);
    // The game's pixel a picture's pixel lies in: 320 across the 1280, 224 down the 960.
    let cell = |x: u32, y: u32| (((x as f32 + 0.5) * 320.0 / w as f32) as u32, ((y as f32 + 0.5) * 224.0 / h as f32) as u32);
    let (left, top) = pixel_of([-0.9, 0.9, 4.0], w, h);
    let (right, bottom) = pixel_of([0.9, -0.9, 4.0], w, h);
    let (left, right, top, bottom) = (left.min(right), left.max(right), top.min(bottom), top.max(bottom));
    assert!(right - left > 200 && bottom - top > 200, "the glow's inside: {left}..{right}, {top}..{bottom}");
    let wall_laid = [20.0f32, 12.0, 4.0];
    let mut dots = std::collections::HashMap::new();
    for (x, y) in (top..bottom).flat_map(|y| (left..right).map(move |x| (x, y))) {
        assert_eq!(bare.rgb(x, y), wall_laid.map(byte), "the wall without the glow: the Color Look's");
        let got = d.rgb(x, y).map(|v| v as u32);
        let first = *dots.entry(cell(x, y)).or_insert(got);
        assert_eq!(got, first, "one value a game pixel: the dot at ({x}, {y}), game pixel {:?}", cell(x, y));
    }
    let values: std::collections::HashSet<[u32; 3]> = dots.values().copied().collect();
    assert!(values.len() > 8, "the glow's steps across it: {}", values.len());
    // Each dot is one of the console's own values: the wall's with its dot, and the glow's whole steps over it.
    for v in &values {
        for k in 0..3 {
            assert!((0..32).any(|n| byte(8.0 * n as f32) as u32 == v[k]), "the console's own steps: {v:?}");
        }
    }
}

/// The original's dots over the effects' area with no second drawing (gpu::area `mark`, output.wgsl `fs_grade`) on a
/// picture larger than the game's, round a small lamp, up to 3 of the game's pixels from it; farther out, and in a
/// frame with no light layer, the picture is as it was.
/// - Effects Large: every pixel of the picture lying in one of the game's
///   pixels moves by that game pixel's one dot (how far the console's dot and 5-bit cut move the picture's value at the
///   game pixel's middle), so what is under it keeps its own detail, pixel for pixel.
/// - Effects Fine: every pixel is the console's own value of what is drawn there (its own value,
///   the dot of the game pixel it lies in, the cut), so a dot is cut where the wall's value changes inside it.
#[test]
fn the_originals_dots_are_laid_over_the_picture_as_it_is_drawn() {
    use gpu::picture::{Effects, Picture};
    const DOTS: [[i32; 4]; 4] = [[-4, 0, -3, 1], [2, -2, 3, -1], [-3, 1, -4, 0], [3, -1, 2, -2]];
    let mut r = with_colours();
    let lamp_mesh = five_bit_square(&mut r, "offset-lamp", [20, 4, 4], true, 96, 0.2);
    let eight = wgpu::TextureFormat::Rgba8Unorm;
    // A wall whose colour runs across it, so its value changes inside each of the game's pixels.
    let colours = [[40, 60, 44], [250, 180, 120], [40, 60, 44], [250, 180, 120]];
    let mut wall = plain_item(Shape::Shaded { corners: facing(0.0, 0.0, 6.0, 0.6), places: [[0.0; 2]; 4], colours });
    wall.dither = true;
    let (w, h) = (1280u32, 960u32);
    let scene = |lamp: bool| {
        let mut f = frame(vec![]);
        if lamp {
            let mut m = model(2, &lamp_mesh, at(0.0, 0.0, 4.0));
            m.look.light = Some("boiler-lamps");
            f.models.push(m);
        }
        f.items = vec![wall.clone()];
        f
    };
    // The picture's whole value (0 .. 248) an output's byte shows.
    let value = |b: f32| (0..=248).find(|&v| byte(v as f32) == b).expect("a whole value's byte") as i32;
    let values = |d: &Drawn, x: u32, y: u32| d.rgb(x, y).map(value);
    r.set_picture(Picture::PLAIN);
    let plain = draw(&mut r, &scene(false), None, w, h, eight);
    let with_lamp = draw(&mut r, &scene(true), None, w, h, eight);
    r.set_picture(Picture { effects: Effects::Fine, ..Picture::PLAIN });
    assert!(draw(&mut r, &scene(false), None, w, h, eight).bytes == plain.bytes, "no light layer: the picture as it was");
    let fine = draw(&mut r, &scene(true), None, w, h, eight);
    r.set_picture(Picture { effects: Effects::Large, ..Picture::PLAIN });
    assert!(draw(&mut r, &scene(false), None, w, h, eight).bytes == plain.bytes, "no light layer: the picture as it was");
    let d = draw(&mut r, &scene(true), None, w, h, eight);
    let cell = |x: u32, y: u32| (((x as f32 + 0.5) * 320.0 / w as f32) as i32, ((y as f32 + 0.5) * 224.0 / h as f32) as i32);
    let lamp: std::collections::HashSet<(i32, i32)> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).filter(|&(x, y)| with_lamp.rgb(x, y) != plain.rgb(x, y)).map(|(x, y)| cell(x, y)).collect();
    assert!(!lamp.is_empty() && lamp.len() < 2000, "the lamp: {} of the game's pixels", lamp.len());
    let reach = |c: (i32, i32)| lamp.iter().map(|&(a, b)| (a - c.0).abs().max((b - c.1).abs())).min().unwrap();
    let (mut near, mut far, mut varied, mut cut) = (0, 0, 0, 0);
    for (x, y) in (300..660u32).flat_map(|y| (440..840u32).map(move |x| (x, y))) {
        let c = cell(x, y);
        let from = reach(c);
        if from == 0 {
            continue;
        }
        let (was, now) = (values(&plain, x, y), values(&d, x, y));
        if from > 3 {
            assert_eq!(now, was, "at ({x}, {y}), {from} from the lamp: the picture as it was");
            assert_eq!(values(&fine, x, y), was, "fine, at ({x}, {y}), {from} from the lamp: the picture as it was");
            far += 1;
            continue;
        }
        // The game pixel's middle, and the console's value there: the game's own (Full Color's 4 higher) with the dot.
        let middle = (((c.0 as f32 + 0.5) * w as f32 / 320.0) as u32, ((c.1 as f32 + 0.5) * h as f32 / 224.0) as u32);
        let there = values(&plain, middle.0, middle.1);
        let dot = DOTS[(c.1 & 3) as usize][(c.0 & 3) as usize];
        let want: [i32; 3] = std::array::from_fn(|k| was[k] + ((there[k] + 4 + dot) >> 3).clamp(0, 31) * 8 - there[k]);
        assert_eq!(now, want, "at ({x}, {y}), game pixel {c:?}: its own value {was:?} moved by the dot of {there:?}");
        let own: [i32; 3] = std::array::from_fn(|k| ((was[k] + 4 + dot) >> 3).clamp(0, 31) * 8);
        assert_eq!(values(&fine, x, y), own, "fine, at ({x}, {y}), game pixel {c:?}: the console's value of its own {was:?}");
        near += 1;
        varied += (was != there) as u32;
        cut += (own != want) as u32;
    }
    assert!(near > 500 && far > 500 && varied > near / 4 && cut > 0, "round the lamp {near}, farther {far}, not the middle's value {varied}, fine dots cut {cut}");
}

/// The Color Look Original Dither (gpu::picture `ORIGINAL`; docs/notes/original-look.md): the original's own picture.
/// A write the game dithers is the console's own value (the 4x4 dot at the game's pixel, cut to the 5-bit step) whatever
/// the jitter's values, at native and at Resolution 2x (each dot 2 x 2 of the picture's pixels); one it does not dither
/// its 5 bits; an averaged layer and a quarter added, in the 3D and the 2D, on whole 5-bit steps as the console's
/// (the half and the quarter's fraction dropped); the effects' area with Effects Full Color keeps Full Color, and with
/// Original Dither is the original's like the rest.
#[test]
fn the_original_dither_is_the_consoles_own_picture() {
    use gpu::picture::{ColorLook, Effects, Jitter, Picture, Resolution, Scale};
    const DOTS: [[i32; 4]; 4] = [[-4, 0, -3, 1], [2, -2, 3, -1], [-3, 1, -4, 0], [3, -1, 2, -2]];
    let column = |x: u32, across: f32| ((x as f32 + 0.5) * 320.0 / across) as usize;
    let console = |dot: i32| [18, 102, 174].map(|v: i32| byte((((v + dot) >> 3).clamp(0, 31) * 8) as f32));
    let mut r = renderer();
    let dithered = five_bit_square(&mut r, "original-dithered", [3, 17, 29], true, 96, 50.0);
    let plain = five_bit_square(&mut r, "original-plain", [3, 17, 29], false, 96, 50.0);
    let eight = wgpu::TextureFormat::Rgba8Unorm;
    let original = |p: Picture| {
        let mut p = Picture { jitter: Jitter { on: false, strength: 36, colour: 39, grain: 300, ..p.jitter }, ..p };
        p.set_color_look(ColorLook::OriginalDither);
        p
    };
    r.set_picture(original(Picture::PLAIN));
    let d = draw(&mut r, &frame(vec![model(1, &dithered, at(0.0, 0.0, 5.0))]), None, 299, 224, eight);
    for (x, y) in (100..108u32).flat_map(|y| (100..108u32).map(move |x| (x, y))) {
        assert_eq!(d.rgb(x, y), console(DOTS[(y & 3) as usize][column(x, 298.0) & 3]), "the console's dot at ({x}, {y})");
    }
    let d = draw(&mut r, &frame(vec![model(1, &plain, at(0.0, 0.0, 5.0))]), None, 299, 224, eight);
    assert_eq!(d.rgb(101, 102), [16.0, 96.0, 168.0].map(byte), "not dithered by the game: its 5 bits, no dots");
    // Resolution 2x laid by Sharpest on 1280 x 960 (each of the picture's pixels 2 x 2 from (0, 32)): each dot 4 x 4 of
    // the screen's pixels, on the game's own grid.
    r.set_picture(original(Picture { resolution: Resolution::Times(2), scale: Scale::Sharpest, ..Picture::PLAIN }));
    let d = draw(&mut r, &frame(vec![model(1, &dithered, at(0.0, 0.0, 5.0))]), None, 1280, 960, eight);
    for (x, y) in (400..432u32).flat_map(|y| (600..632u32).map(move |x| (x, y))) {
        let (gx, gy) = (x / 4, (y - 32) / 4);
        assert_eq!(d.rgb(x, y), console(DOTS[(gy & 3) as usize][(gx & 3) as usize]), "the game's pixel ({gx}, {gy}) at ({x}, {y})");
    }
    // The 3D's averaged layer and quarter added over a grey wall (the game's 128, its step 16) of a white see-through
    // texel (its step 31): the console's (16 + 31) / 2 = 23 and 16 + 31 / 4 = 23 steps, 184 both (Full Color: 186, 187).
    add_picture(&mut r, "pictures3d/grey", &solid(128, 128, 128));
    add_picture(&mut r, "pictures3d/bright", &see_through(255, 255, 255));
    add_mesh(&mut r, "meshes/original-wall", &mesh(&[square(facing(0.0, 0.0, 0.0, 9.0), 0)], vec![material("pictures3d/grey", Blend::Opaque, false)], 128));
    for (blend, full) in [(Blend::Average, 186.0), (Blend::AddQuarter, 187.0)] {
        let name = format!("meshes/original-glass-{blend:?}");
        add_mesh(&mut r, &name, &mesh(&[square(facing(0.0, 0.0, 0.0, 1.0), 0)], vec![material("pictures3d/bright", blend, true)], 128));
        let f = frame(vec![model(1, "meshes/original-wall", at(0.0, 0.0, 5.0)), model(2, &name, at(0.0, 0.0, 3.0))]);
        r.set_picture(Picture::PLAIN);
        assert_eq!(draw(&mut r, &f, None, 32, 24, eight).rgb(16, 12), [byte(full); 3], "{blend:?} in Full Color");
        r.set_picture(original(Picture::PLAIN));
        assert_eq!(draw(&mut r, &f, None, 32, 24, eight).rgb(16, 12), [byte(184.0); 3], "{blend:?} in the original's");
    }
    // The 2D's: a white fill averaged and one added a quarter over the game's 128 (a layer farther back).
    for (blend, full) in [(Blend::Average, 186.0), (Blend::AddQuarter, 187.0)] {
        let mut canvas = Canvas::new(Screen { width: 320, height: 224 });
        canvas.add(fill(1, Blend::Opaque, rect(0, 0, 320, 224), grey(128)));
        canvas.add(fill(0, blend, rect(0, 0, 320, 224), grey(255)));
        r.set_picture(Picture::PLAIN);
        assert_eq!(draw(&mut r, &frame(vec![]), Some(&canvas), 32, 24, eight).rgb(16, 12), [byte(full); 3], "2D {blend:?} in Full Color");
        r.set_picture(original(Picture::PLAIN));
        assert_eq!(draw(&mut r, &frame(vec![]), Some(&canvas), 32, 24, eight).rgb(16, 12), [byte(184.0); 3], "2D {blend:?} in the original's");
    }
    // The effects' area: a lamp (a light layer) over the wall; with Effects Full Color the lamp's own pixels in Full
    // Color, the wall far from it the console's; with Original Dither the lamp the console's too.
    let wall = five_bit_square(&mut r, "original-area-wall", [3, 17, 29], true, 96, 50.0);
    let lamp_mesh = five_bit_square(&mut r, "original-area-lamp", [3, 17, 29], true, 96, 0.2);
    let scene = || {
        let mut lamp = model(2, &lamp_mesh, at(0.0, 0.0, 4.0));
        lamp.look.light = Some("boiler-lamps");
        frame(vec![model(1, &wall, at(0.0, 0.0, 5.0)), lamp])
    };
    let (mid, far) = ((149u32, 112u32), (60u32, 40u32));
    r.set_picture(original(Picture { effects: Effects::Full, ..Picture::PLAIN }));
    let d = draw(&mut r, &scene(), None, 299, 224, eight);
    assert!((0..4).all(|k| d.rgb(mid.0 + k, mid.1 + k) == [14.0, 98.0, 170.0].map(byte)), "the lamp in Full Color");
    assert_eq!(d.rgb(far.0, far.1), console(DOTS[(far.1 & 3) as usize][column(far.0, 298.0) & 3]), "the wall far from it");
    r.set_picture(original(Picture { effects: Effects::Dither, ..Picture::PLAIN }));
    let d = draw(&mut r, &scene(), None, 299, 224, eight);
    for (x, y) in [mid, (mid.0 + 1, mid.1 + 2), far] {
        assert_eq!(d.rgb(x, y), console(DOTS[(y & 3) as usize][column(x, 298.0) & 3]), "the original's at ({x}, {y})");
    }
}

/// Resolution 1x on a 960x720 output: the picture drawn at the game's own 320 x 224 (the game's screen filling it) and
/// laid by the Screen Scale: Sharpest each of its pixels exactly 3 x 3 (960 x 672 from (0, 24)); Original the 4:3's
/// three whole steps (896 x 672 from (32, 24)), black around it; Fill all of the 4:3, only the pixels on an edge
/// between two of the picture's mixed.
#[test]
fn a_picture_drawn_below_the_screen_is_laid_by_the_screen_scale() {
    use gpu::picture::{Picture, Resolution, Scale};
    let mut r = renderer();
    let eight = wgpu::TextureFormat::Rgba8Unorm;
    // The 2D: the left half of the game's screen the game's white (shown 255).
    let mut canvas = Canvas::new(Screen { width: 320, height: 224 });
    canvas.add(fill(0, Blend::Opaque, rect(0, 0, 160, 224), Rgb { r: 255, g: 255, b: 255 }));
    let at = |scale| Picture { resolution: Resolution::Times(1), scale, ..Picture::PLAIN };
    // The picture's own pixel (x, y) of its 320 x 224: the game's white on the left half (160 columns), black after.
    let small = |x: u32, _y: u32| if x < 160 { [255.0; 3] } else { [0.0; 3] };
    // Sharpest: each of its 320 x 224 pixels exactly 3 x 3 (960 x 672 from (0, 24)).
    r.set_picture(at(Scale::Sharpest));
    let d = draw(&mut r, &frame(vec![]), Some(&canvas), 960, 720, eight);
    d.save("resolution-1x-sharpest");
    for y in 0..672 {
        for x in 0..960 {
            assert_eq!(d.rgb(x, 24 + y), small(x / 3, y / 3), "each of its pixels 3 x 3: ({x}, {y})");
        }
    }
    assert_eq!(d.rgb(300, 23), [0.0; 3], "black around the picture");
    assert_eq!(d.rgb(300, 696), [0.0; 3], "black around the picture");
    // Original (Version 1's): the 4:3 (896 x 672 from (32, 24)), its rows exactly 3 to each of the picture's, its
    // columns 2 or 3 (320 across 896), nearest.
    r.set_picture(at(Scale::Original));
    let d = draw(&mut r, &frame(vec![]), Some(&canvas), 960, 720, eight);
    d.save("resolution-1x-original");
    for y in 0..672 {
        for x in [0, 100, 445, 446, 447, 448, 895] {
            assert_eq!(d.rgb(32 + x, 24 + y), small(((x as f32 + 0.5) * 320.0 / 896.0) as u32, y / 3), "({x}, {y})");
        }
    }
    assert_eq!(d.rgb(31, 300), [0.0; 3], "black around the picture");
    assert_eq!(d.rgb(928, 300), [0.0; 3], "black around the picture");
    assert_eq!(d.rgb(100, 23), [0.0; 3], "black around the picture");
    assert_eq!(d.rgb(100, 696), [0.0; 3], "black around the picture");
    r.set_picture(at(Scale::Fill));
    let d = draw(&mut r, &frame(vec![]), Some(&canvas), 960, 720, eight);
    d.save("resolution-1x-fill");
    assert_eq!(d.rgb(0, 0), [255.0; 3]);
    assert_eq!(d.rgb(959, 719), [0.0; 3]);
    let between: Vec<u32> = (0..960).filter(|&x| ![0.0, 255.0].contains(&d.rgb(x, 360)[0])).collect();
    assert!(between.len() <= 1, "only the edge's pixel mixed: {between:?}");
    // Native: the window's own pixels, as before.
    r.set_picture(Picture::PLAIN);
    let d = draw(&mut r, &frame(vec![]), Some(&canvas), 960, 720, eight);
    assert_eq!((d.rgb(479, 300), d.rgb(480, 300)), ([255.0; 3], [0.0; 3]));
}

/// The game's own lines (docs/notes/original-resolution.md): at Resolution 1x a screen the game set to 448 lines (its
/// title, menus, item screen, maps) is drawn at 448 lines, play's 224-line screen at 224, both laid in the same
/// rectangle. On 1344x1008, Original lays 896 lines from (75, 56): one of a 448-line screen's lines is 2 rows, one of
/// a 224-line screen's 4; the next picture of the other size changes at once, with nothing of the one before.
#[test]
fn a_picture_is_drawn_at_the_lines_the_game_set_its_screen_to() {
    use gpu::picture::{Picture, Resolution, Scale};
    let mut r = renderer();
    let eight = wgpu::TextureFormat::Rgba8Unorm;
    r.set_picture(Picture { resolution: Resolution::Times(1), scale: Scale::Original, ..Picture::PLAIN });
    let lit_rows = |d: &Drawn| (0..1008).filter(|&y| d.rgb(672, y)[0] > 0.0).collect::<Vec<u32>>();
    // A 448-line screen, its line 101 white: rows 56 + 202 and 203.
    let mut menu = Canvas::new(Screen { width: 320, height: 448 });
    menu.add(fill(0, Blend::Opaque, rect(0, 101, 320, 1), Rgb { r: 255, g: 255, b: 255 }));
    let d = draw(&mut r, &frame(vec![]), Some(&menu), 1344, 1008, eight);
    d.save("resolution-1x-448-lines");
    assert_eq!(lit_rows(&d), vec![258, 259], "one of its 448 lines, 2 rows");
    // Play's 224-line screen, its line 50 white: rows 56 + 200 to 203.
    let mut play = Canvas::new(Screen { width: 320, height: 224 });
    play.add(fill(0, Blend::Opaque, rect(0, 50, 320, 1), Rgb { r: 255, g: 255, b: 255 }));
    let d = draw(&mut r, &frame(vec![]), Some(&play), 1344, 1008, eight);
    assert_eq!(lit_rows(&d), vec![256, 257, 258, 259], "one of its 224 lines, 4 rows");
    // And back: the 448-line screen's picture again, as the first.
    let d = draw(&mut r, &frame(vec![]), Some(&menu), 1344, 1008, eight);
    assert_eq!(lit_rows(&d), vec![258, 259]);
}
