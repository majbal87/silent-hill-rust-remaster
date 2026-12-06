// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The window's other size: a Resolution level's picture is laid on an output taller than it and native on one no
//! taller, so the switch between a window and the full screen (Cmd+F, the green button) in play can meet settings no
//! picture has asked yet. Told the window's other sizes (`Renderer::set_other_sizes`), the renderer asks a picture's own
//! settings for those sizes too whenever it first asks them, and keeps them made, so the switch finds nothing to make
//! (it stood the game still while its programs were read or made). With HDR in use as well: a start's first pictures
//! are drawn without HDR's planes (the screen gives no room yet), the later ones with them.
//!
//! On the card, never a window. Without a card it fails and says so.

use std::time::{Duration, Instant};

use engine::scene::{Camera, Frame, Transform};
use gpu::picture::{Picture, Resolution};
use gpu::{Gpu, Offscreen, Renderer};

const FLOAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// The game's default window (896 x 672 points) and a full screen of 1696 lines, in pixels: Resolution 6x (1344 lines)
/// is native in the one and laid in the other.
const WINDOW: [u32; 2] = [1792, 1344];
const FULL: [u32; 2] = [2704, 1696];

/// A step of play: seen through the camera.
fn play() -> Frame {
    Frame { camera: Camera { world: Transform::IDENTITY, distance: 224.0, screen: [320.0, 224.0], cut: false }, screen_effects: true, ..Frame::default() }
}

/// As the window: play's scene offered until every program asked is made (never drawn before), then drawn.
fn draw(r: &mut Renderer, [w, h]: [u32; 2]) -> Duration {
    let frame = play();
    let started = Instant::now();
    while !r.ready_for(&frame) {
        assert!(started.elapsed() < Duration::from_secs(300), "the programs were never all made");
        std::thread::sleep(Duration::from_millis(5));
    }
    let held = started.elapsed();
    let out = Offscreen::new(r.gpu(), w, h, FLOAT);
    r.draw(&frame, None, &out.output());
    held
}

/// Play at Resolution 6x in the window, the renderer told the window's other sizes `other_outs`, with HDR in use or
/// not (`hdr`: as a start in the window, first with no room above white, then with room); then the first picture in
/// full screen: how many programs it asked that were not asked before, and how long play's next step was held for
/// them.
fn the_switch(other_outs: &[[u32; 2]], hdr: bool) -> (u32, Duration) {
    let gpu = Gpu::headless().unwrap_or_else(|e| panic!("NO GRAPHICS CARD: {e}. This test draws on a graphics card and checked nothing here."));
    let mut r = Renderer::new(gpu, None);
    let picture = Picture { resolution: Resolution::Times(6), ..Picture::PLAIN };
    r.set_picture(picture);
    r.set_black_level(gpu::BlackLevel::default());
    r.set_other_sizes(other_outs);
    if hdr {
        let look = engine::hdr::Looks::default().lit;
        r.set_hdr(Some(gpu::hdr::HdrOn { headroom: 1.0, look: look.clone() }));
        draw(&mut r, WINDOW);
        r.set_hdr(Some(gpu::hdr::HdrOn { headroom: 4.0, look }));
    }
    draw(&mut r, WINDOW);
    draw(&mut r, WINDOW);
    let (asked, lit) = r.preparing().map_or((0, false), |(_, asked, settings)| (asked, settings.iter().any(|s| s.contains("lit: true, hdr_on: true"))));
    assert_eq!(lit, hdr, "the pictures drawn with HDR's planes exactly when HDR is in use with room");
    // Full screen: the picture after the switch asks what it needs; the step after it is held until that is made.
    let frame = play();
    let out = Offscreen::new(r.gpu(), FULL[0], FULL[1], FLOAT);
    r.draw(&frame, None, &out.output());
    let new = r.preparing().map_or(0, |(_, now, _)| now) - asked;
    (new, draw(&mut r, FULL))
}

#[test]
fn the_switch_to_full_screen_finds_its_programs_made() {
    for hdr in [false, true] {
        let (new, held) = the_switch(&[], hdr);
        eprintln!("HDR in use {hdr}, without the window's other size: the first full-screen picture asked {new} new programs, play held {held:?}");
        assert!(new > 0, "the case itself: at 6x the full screen's picture is laid, the window's native, and nothing asked the laid one's programs");
        let (new, held) = the_switch(&[FULL, WINDOW], hdr);
        eprintln!("HDR in use {hdr}, with it: {new} new programs, play held {held:?}");
        assert_eq!(new, 0, "the pictures' own settings were asked for the full screen's size too: the switch asks nothing");
    }
}
