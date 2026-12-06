// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! HDR turned on and off again while its drawing is still being made aside (the window's rule, `set_looks_aside`:
//! made on a thread of its own, never waited for): the still picture after it is the one on screen again
//! (`Renderer::repeats`), as before HDR was touched, so a menu, the pause or a map is shown from the held picture and
//! not drawn at every refresh for the rest of the session.
//!
//! This test needs a graphics card. Without one it fails and says so: nothing passes unchecked.

use std::time::{Duration, Instant};

use engine::scene::{Camera, Frame, Frames, Transform};
use gpu::hdr::HdrOn;
use gpu::{Gpu, Offscreen, Renderer};

const FLOAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const SIZE: [u32; 2] = [64, 48];

fn still() -> Frame {
    let camera = Camera { world: Transform::IDENTITY, distance: 224.0, screen: [320.0, 224.0], cut: false };
    Frame { camera, screen_effects: true, ..Frame::default() }
}

/// Whether the still picture comes to be the one on screen again within `within`, drawn as the window draws it: each
/// refresh asked first, drawn only when it is not.
fn comes_to_repeat(r: &mut Renderer, frames: &Frames, out: &Offscreen, within: Duration) -> bool {
    let until = Instant::now() + within;
    loop {
        if r.repeats(frames, 0.5, None, SIZE, FLOAT) {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        r.draw_frames(frames, 0.5, None, &out.output());
        std::thread::sleep(Duration::from_millis(8));
    }
}

#[test]
fn hdr_on_and_off_again_while_its_drawing_is_made_leaves_a_still_picture_the_one_on_screen_again() {
    let gpu = match Gpu::headless() {
        Ok(gpu) => gpu,
        Err(e) => panic!("NO GRAPHICS CARD: {e}. This test draws on a graphics card and checked nothing here."),
    };
    let mut r = Renderer::new(gpu, None);
    if !r.gpu().hdr_planes {
        return;
    }
    r.set_looks_aside(true);
    let mut frames = Frames::new();
    frames.hand_over(&mut still());
    frames.hand_over(&mut still());
    let out = Offscreen::new(r.gpu(), SIZE[0], SIZE[1], FLOAT);
    // Without HDR: drawn, then the one on screen again.
    assert!(comes_to_repeat(&mut r, &frames, &out, Duration::from_secs(20)), "a still picture without HDR never repeats");
    // HDR on for one picture (its drawing starts on its thread), and off again at once.
    let look = engine::hdr::ProfileLook::from_settings(&engine::settings::Settings::default(), "dark");
    r.set_hdr(Some(HdrOn { headroom: 4.0, look }));
    assert!(!r.repeats(&frames, 0.5, None, SIZE, FLOAT), "HDR turned on: a picture of its own");
    r.draw_frames(&frames, 0.5, None, &out.output());
    r.set_hdr(None);
    assert!(
        comes_to_repeat(&mut r, &frames, &out, Duration::from_secs(20)),
        "HDR off again while its drawing was being made: the still picture is drawn at every refresh from then on"
    );
    // HDR on again later: its drawing, made meanwhile, is taken in and the picture settles the same way.
    let look = engine::hdr::ProfileLook::from_settings(&engine::settings::Settings::default(), "dark");
    r.set_hdr(Some(HdrOn { headroom: 4.0, look }));
    assert!(comes_to_repeat(&mut r, &frames, &out, Duration::from_secs(20)), "HDR on again: the still picture never repeats");
}
