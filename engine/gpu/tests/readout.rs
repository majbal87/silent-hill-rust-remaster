// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The readout over the finished picture (gpu::overlay, `Renderer::set_readout`): drawn into an offscreen picture and
//! read back. With none set the picture is the one drawn before there was any, byte for byte; with one set only its own
//! pixels differ, in the pass that writes the output whichever that is (the grade and final as one, or the final pass
//! under the 2D); a new reading of the same size shows with the next picture.
//!
//! These tests need a graphics card. Without one each fails and says so: nothing passes unchecked.

use engine::draw2d::{self, Canvas, Draw, DrawKind, Rgb, Screen};
use engine::scene::{Blend, Camera, Frame, Transform};
use gpu::{Gpu, Offscreen, Renderer, Strip};

const PLAIN: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const FLOAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// A picture wider than 4:3: the game's screen in its middle 64, a bar of 16 pixels each side.
const SIZE: [u32; 2] = [96, 48];
/// The readout's place: in the left bar.
const AT: [u32; 4] = [2, 3, 8, 4];

fn renderer() -> Renderer {
    match Gpu::headless() {
        Ok(gpu) => Renderer::new(gpu, None),
        Err(e) => panic!("NO GRAPHICS CARD: {e}. The readout's tests draw on a graphics card and checked nothing here."),
    }
}

fn frame() -> Frame {
    Frame { camera: Camera { world: Transform::IDENTITY, distance: 224.0, screen: [320.0, 224.0], cut: false }, screen_effects: true, ..Frame::default() }
}

/// The game's 2D with a grey square on it (the picture then takes the grade and the final pass, not the two as one).
fn canvas() -> Canvas {
    let mut c = Canvas::new(Screen { width: 320, height: 224 });
    c.add(Draw { layer: 0, blend: Blend::Opaque, dither: false, kind: DrawKind(0), shape: draw2d::Shape::Fill { rect: draw2d::Rect { x: 0, y: 0, width: 40, height: 40 }, rgb: Rgb { r: 100, g: 100, b: 100 } } });
    c
}

/// A reading of one `texel`; `before`: the strip handed over before it, whose texture it is written into (as the
/// game's readout hands over each second's: app readout.rs), else a texture of its own.
fn readout(r: &Renderer, texel: [u8; 4], before: Option<&Strip>) -> Strip {
    Strip::new(&r.gpu().device, AT, &texel.repeat((AT[2] * AT[3]) as usize), before).expect("a strip")
}

fn draw(r: &mut Renderer, canvas: Option<&Canvas>, format: wgpu::TextureFormat) -> Vec<u8> {
    let out = Offscreen::new(r.gpu(), SIZE[0], SIZE[1], format);
    r.draw(&frame(), canvas, &out.output());
    out.read(r.gpu())
}

/// The pixel at (x, y): its red, as the screen's value 0 to 1.
fn red(bytes: &[u8], format: wgpu::TextureFormat, x: u32, y: u32) -> f32 {
    let i = (y * SIZE[0] + x) as usize;
    match format {
        FLOAT => half(u16::from_le_bytes([bytes[i * 8], bytes[i * 8 + 1]])),
        _ => bytes[i * 4] as f32 / 255.0,
    }
}

fn half(bits: u16) -> f32 {
    let (e, m) = ((bits >> 10) & 31, (bits & 1023) as f32);
    let v = match e {
        0 => m / 1024.0 * 2f32.powi(-14),
        _ => (1.0 + m / 1024.0) * 2f32.powi(e as i32 - 15),
    };
    if bits & 0x8000 != 0 { -v } else { v }
}

fn inside(x: u32, y: u32) -> bool {
    (AT[0]..AT[0] + AT[2]).contains(&x) && (AT[1]..AT[1] + AT[3]).contains(&y)
}

#[test]
fn only_its_own_pixels_differ_and_none_set_is_the_picture_as_before() {
    let mut r = renderer();
    let over = canvas();
    for format in [PLAIN, FLOAT] {
        for canvas in [None, Some(&over)] {
            let what = format!("{format:?}, {}", if canvas.is_some() { "under the 2D" } else { "the scene alone" });
            let bytes_each = if format == FLOAT { 8 } else { 4 };
            let before = draw(&mut r, canvas, format);
            let white = readout(&r, [255, 255, 255, 255], None);
            r.set_readout(Some(white.clone()));
            let on = draw(&mut r, canvas, format);
            for y in 0..SIZE[1] {
                for x in 0..SIZE[0] {
                    let i = ((y * SIZE[0] + x) * bytes_each) as usize;
                    if inside(x, y) {
                        assert!((red(&on, format, x, y) - 1.0).abs() < 0.01, "{what}: the readout's white at {x},{y}: {}", red(&on, format, x, y));
                    } else {
                        assert_eq!(on[i..i + bytes_each as usize], before[i..i + bytes_each as usize], "{what}: {x},{y} is not the readout's");
                    }
                }
            }
            // A new reading of the same size: written into the texture kept, shown with the next picture.
            let black = readout(&r, [0, 0, 0, 255], Some(&white));
            r.set_readout(Some(black.clone()));
            let next = draw(&mut r, canvas, format);
            assert!(red(&next, format, AT[0] + 1, AT[1] + 1).abs() < 0.01, "{what}: the new reading");
            // A clear texel leaves the picture as it is (written into the same texture again).
            r.set_readout(Some(readout(&r, [0, 0, 0, 0], Some(&black))));
            assert_eq!(draw(&mut r, canvas, format), before, "{what}: clear texels");
            r.set_readout(None);
            assert_eq!(draw(&mut r, canvas, format), before, "{what}: none set, the picture as before");
        }
    }
}
