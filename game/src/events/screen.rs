// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! What an event shows on the screen (the facts of the translation's gfx/display.rs:248-270, :550-640 and
//! event/screen.rs:20-80): the event's fades to black or white, and the cutscene's black borders, sliding in or out
//! over a second at the front of the screen, the camera looking down by how far in they are and, outside a cutscene,
//! the camera's projection narrowing with them (the camera's frame gives it to the view, `camera::follow`). Their step
//! and shade are `w.events.borders` (decision MSGHOME).

use engine::Services;
use engine::draw2d::{Blend, Corners, Draw, DrawKind, Rect, Rgb, Shape, TexId, Tint};

use crate::fade::{PICTURE_LAYER, at, continue_fade, fade_idle, faded_out, overlay};
use crate::play::{MUSIC_PAUSE, SESSION_CUTSCENE};
use crate::{World, map, next_play_step_at};

use super::steps::next_step;

/// The cutscene borders' step and shade (how far in they are, 4.12: 4095 all in).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Borders {
    pub step: i32,
    pub shade: i32,
}

/// The borders' steps: gone (then none), none, starting to slide in, sliding in, shown at once (a map's code sets it),
/// all in, starting to slide out, sliding out.
pub const BORDERS_GONE: i32 = 0;
pub const BORDERS_NONE: i32 = 1;
pub const BORDERS_IN_START: i32 = 18;
pub const BORDERS_SLIDING_IN: i32 = 19;
pub const BORDERS_SHOWN: i32 = 20;
pub const BORDERS_ALL_IN: i32 = 21;
pub const BORDERS_OUT_START: i32 = 22;
pub const BORDERS_SLIDING_OUT: i32 = 23;

/// The shade all in.
const ALL_IN: i32 = 4095;

/// The borders' overlay layer, and their kind of draw.
const BORDERS_LAYER: i32 = 4;
const BORDERS_KIND: DrawKind = DrawKind(70);

/// The borders' quads from the screen's centre: x across, the screen's edge and the inner edge's y for the top one
/// and the bottom one (the game's border quads, BODYPROG's data).
const LEFT: i32 = -160;
const RIGHT: i32 = 160;
const TOP: (i32, i32) = (-112, -96);
const BOTTOM: (i32, i32) = (112, 96);

/// The projection distance the borders narrow it to, all in.
const NARROWEST: i32 = 377;

/// Starts sliding the borders in.
pub fn show_borders(w: &mut World) {
    w.events.borders.step = BORDERS_IN_START;
}

/// Starts sliding the borders out.
pub fn hide_borders(w: &mut World) {
    w.events.borders.step = BORDERS_OUT_START;
}

/// Whether the borders are all the way in.
pub fn borders_shown(w: &World) -> bool {
    w.events.borders.step == BORDERS_ALL_IN
}

/// Whether the borders are gone.
pub fn borders_gone(w: &World) -> bool {
    w.events.borders.step == BORDERS_NONE
}

/// One frame of the cutscene's black borders (display.rs:576-640): the camera handed its elevation from the shade;
/// nothing more while the music is paused (a still picture over the game); the borders slid in or out by the frame's
/// time step, drawn at overlay layer 4 subtracting their shade from the picture; and outside a cutscene the camera's
/// projection narrowed by how far in they are (set as the camera's own value, which its frame later in the tick gives
/// the view; Version 1 the same: reference/v1/native/src/gfx/display.rs:559-615, the borders before the camera in the
/// tick, reference/v1/native/src/core/game_states.rs:138-146).
pub fn update_borders(w: &mut World, s: &mut Services<'_>) {
    w.camera.set_elevation(w.events.borders.shade as i16);
    if w.sound.requests.music_flags & MUSIC_PAUSE != 0 {
        return;
    }
    let delta = w.clock.delta_time;
    let b = &mut w.events.borders;
    match b.step {
        step @ (BORDERS_IN_START | BORDERS_SLIDING_IN) => {
            if step == BORDERS_IN_START {
                b.step = b.step.wrapping_add(1);
            }
            b.shade = b.shade.wrapping_add(delta);
            if b.shade >= ALL_IN {
                b.shade = ALL_IN;
                b.step = b.step.wrapping_add(1);
            }
        }
        step @ (BORDERS_SHOWN | BORDERS_OUT_START | BORDERS_ALL_IN) => {
            if step != BORDERS_ALL_IN {
                b.shade = ALL_IN;
                b.step = b.step.wrapping_add(1);
            }
        }
        BORDERS_SLIDING_OUT => {
            b.shade = b.shade.wrapping_sub(delta);
            if b.shade <= 0 {
                b.shade = 0;
                b.step = BORDERS_GONE;
                return;
            }
        }
        BORDERS_GONE => {
            b.shade = 0;
            b.step = BORDERS_NONE;
            w.play.session_flags &= !SESSION_CUTSCENE;
            return;
        }
        BORDERS_NONE => return,
        _ => {}
    }
    let shade = w.events.borders.shade;
    draw_borders(s, shade);
    if w.play.session_flags & SESSION_CUTSCENE == 0 {
        let height = w.view.screen.height as i32;
        let distance = height.wrapping_add(NARROWEST.wrapping_sub(height).wrapping_mul(shade) >> 12) as i16;
        w.camera.set_projection(distance);
    }
}

/// The two borders at overlay layer 4, the bottom one drawn before the top one (the game links the top first): each
/// a quad across the screen, its edge's corners at shade/16 and its inner corners at shade/32 (full once all in),
/// subtracted from the picture, dithered.
fn draw_borders(s: &mut Services<'_>, shade: i32) {
    let outer = (shade >> 4) as u8;
    let inner = if shade == ALL_IN { 255 } else { (shade >> 5) as u8 };
    let grey = |v: u8| Rgb { r: v, g: v, b: v };
    let rgb = [grey(outer), grey(outer), grey(inner), grey(inner)];
    for (edge, inside) in [BOTTOM, TOP] {
        let canvas = &mut *s.canvas;
        let corners = [at(canvas, LEFT, edge), at(canvas, RIGHT, edge), at(canvas, LEFT, inside), at(canvas, RIGHT, inside)];
        canvas.add(Draw {
            layer: overlay(BORDERS_LAYER),
            blend: Blend::Subtract,
            dither: true,
            kind: BORDERS_KIND,
            shape: Shape::Shaded { corners: Corners::Four(corners), rgb },
        });
    }
}

// ---- The event's fades (event/screen.rs:20-80) ----

/// The fade commands: start, wait until done, or the stage on the play state's counter 2 (start, then wait).
pub const FADE_START: u32 = 0;
pub const FADE_WAIT: u32 = 1;
pub const FADE_AUTO: u32 = 2;

/// What fades: the picture to black or white, the screen's borders, or the cutscene's borders (which also mark a
/// cutscene running).
pub const FADE_BLACK: i32 = 0;
pub const FADE_WHITE: i32 = 1;
pub const FADE_SCREEN_BORDERS: i32 = 2;
pub const FADE_CUTSCENE_BORDERS: i32 = 3;

/// Fades the picture out (`fade_out`) or in, to or from black or white at `speed` (4.12 a second; 0 the default), or
/// slides the borders in or out; or waits until that is done, then moves the step on (`sub`: the sub-step).
pub fn screen_fade(w: &mut World, command: u32, fade_out: bool, kind: i32, speed: i32, sub: bool) {
    let stage = if command != FADE_AUTO { command } else { w.states.play_steps[2] as u32 };
    match stage {
        FADE_START => {
            if kind != FADE_SCREEN_BORDERS {
                w.fade.speed = speed;
            }
            if fade_out {
                match kind {
                    FADE_BLACK => continue_fade(w, false, false),
                    FADE_WHITE => continue_fade(w, false, true),
                    _ => {
                        show_borders(w);
                        if kind == FADE_CUTSCENE_BORDERS {
                            w.play.session_flags |= SESSION_CUTSCENE;
                        }
                    }
                }
            } else {
                match kind {
                    FADE_BLACK => continue_fade(w, true, false),
                    FADE_WHITE => continue_fade(w, true, true),
                    _ => hide_borders(w),
                }
            }
            if command != FADE_START {
                crate::next_play_step_at(w, 2);
            }
        }
        FADE_WAIT => {
            let done = if kind < FADE_SCREEN_BORDERS {
                !fade_out && fade_idle(w) || fade_out && faded_out(w)
            } else {
                !fade_out && borders_gone(w) || fade_out && borders_shown(w)
            };
            if done {
                next_step(w, sub);
            }
        }
        _ => {}
    }
}

// ---- The still pictures an event shows (event/screen.rs) ----

/// The still-picture commands: read the picture, wait for it (the game's wait: the file queue empty and the chunks in
/// view in), draw it; or the stage on the play state's counter 2 (read and wait).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureCommand {
    Read,
    AwaitRead,
    Draw,
    Auto,
}

/// A still picture's whole height and the width the game draws it at, from the screen's centre (320 x 240 texels).
const PICTURE_WIDTH: i32 = 320;
const PICTURE_HEIGHT: i32 = 240;
/// A picture's own brightness (128 of 255: the picture's texels unchanged).
const NORMAL_LEVEL: u8 = 128;
/// A still picture's kind of draw (the event's own, apart from a paper map's).
pub(crate) const STILL_PICTURE: DrawKind = DrawKind(71);

/// How the game draws a still picture, which says whether it is dithered (the canvas's rule, engine::draw2d `Draw`):
/// as tinted quads (Version 1's gfx/display.rs `draw_picture_quads` and the cross-fade, three strips at the level),
/// which the console dithers, its dither on; or as sprites (`draw_picture`, rectangles at the level), which it never
/// dithers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawn {
    Quads,
    Sprites,
}

impl Drawn {
    fn dithered(self) -> bool {
        self == Drawn::Quads
    }
}

/// The event's still pictures: the read of the first (the picture commands' and the messages over a picture) and the
/// second, and the brightness the next draw takes (none: the picture's own; each draw uses it once).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EventPictures {
    pub first: Option<u32>,
    pub second: Option<u32>,
    pub level: Option<u8>,
}

/// The file `file`'s picture read into the event's first place (a later read of the same place replaces it).
pub fn read_picture(w: &mut World, s: &mut Services<'_>, file: i32) {
    let name = w.data.record_name(file);
    w.events.pictures.first = Some(w.files.request_picture(s.loads, &name));
}

/// The picture commands: read (with `Auto`, then wait until it is in, moving the step on: the sub-step with `sub`) or
/// draw the event's first picture.
pub fn picture(w: &mut World, s: &mut Services<'_>, command: PictureCommand, file: i32, sub: bool) {
    let stage = match command {
        PictureCommand::Auto if w.states.play_steps[2] == 0 => PictureCommand::Read,
        PictureCommand::Auto => PictureCommand::AwaitRead,
        other => other,
    };
    match stage {
        PictureCommand::Read => {
            read_picture(w, s, file);
            if command != PictureCommand::Read {
                next_play_step_at(w, 2);
                if map::chunks_loaded(w, s) {
                    next_step(w, sub);
                }
            }
        }
        PictureCommand::AwaitRead => {
            if map::chunks_loaded(w, s) {
                next_step(w, sub);
            }
        }
        PictureCommand::Draw => draw_picture(w, s),
        PictureCommand::Auto => {}
    }
}

/// The event's first picture drawn at the front of the 3D picture at the brightness asked for (then the picture's own
/// again), the music paused meanwhile (the frame's rest not run): the picture command's draw, as quads.
pub fn draw_picture(w: &mut World, s: &mut Services<'_>) {
    draw_event_picture(w, s, Drawn::Quads);
}

/// The event's first picture drawn as `draw_picture` does, but as sprites: a place's own draw of it (Version 1's
/// gfx/display.rs `draw_picture`: the door panel of map5_s01).
pub fn draw_picture_sprites(w: &mut World, s: &mut Services<'_>) {
    draw_event_picture(w, s, Drawn::Sprites);
}

fn draw_event_picture(w: &mut World, s: &mut Services<'_>, drawn: Drawn) {
    let level = w.events.pictures.level.take().unwrap_or(NORMAL_LEVEL);
    let tex = w.events.pictures.first.and_then(|n| w.files.picture(n));
    if let Some(tex) = tex {
        draw_whole(s, tex, Blend::Opaque, level, drawn);
    }
    w.sound.requests.music_flags |= MUSIC_PAUSE;
}

/// Part `src` of the read picture `read` drawn at (`x`, `y`) from the screen's centre, with `blend`, at `level` (its
/// own brightness at 128) as a sprite, so never dithered (over the picture: the door of the plates').
#[allow(clippy::too_many_arguments)]
pub fn draw_picture_part(w: &World, s: &mut Services<'_>, read: Option<u32>, src: Rect, x: i32, y: i32, blend: Blend, level: u8) {
    let Some(tex) = read.and_then(|n| w.files.picture(n)) else { return };
    let canvas = &mut *s.canvas;
    let (right, bottom) = (x + src.width, y + src.height);
    let dst = [at(canvas, x, y), at(canvas, right, y), at(canvas, x, bottom), at(canvas, right, bottom)];
    let tint = level as f32 / NORMAL_LEVEL as f32;
    canvas.add(Draw {
        layer: PICTURE_LAYER,
        blend,
        dither: Drawn::Sprites.dithered(),
        kind: STILL_PICTURE,
        shape: Shape::Picture { tex, src, dst, tint: Tint { r: tint, g: tint, b: tint } },
    });
}

/// Picture `tex` drawn whole at the front of the 3D picture (a picture's 240 rows from the screen's centre: the
/// picture wider than 224 lines runs past them) with `blend`, at brightness `level`, `drawn` as the game draws it:
/// as quads dithered (half a 5-bit step darker on average than the texels at level 128, as Version 1 shows the Door
/// of Eclipse's locks), as sprites not.
fn draw_whole(s: &mut Services<'_>, tex: TexId, blend: Blend, level: u8, drawn: Drawn) {
    let canvas = &mut *s.canvas;
    let (left, right) = (-PICTURE_WIDTH / 2, PICTURE_WIDTH / 2);
    let (top, bottom) = (-PICTURE_HEIGHT / 2, PICTURE_HEIGHT / 2);
    let dst = [at(canvas, left, top), at(canvas, right, top), at(canvas, left, bottom), at(canvas, right, bottom)];
    let tint = level as f32 / NORMAL_LEVEL as f32;
    canvas.add(Draw {
        layer: PICTURE_LAYER,
        blend,
        dither: drawn.dithered(),
        kind: STILL_PICTURE,
        shape: Shape::Picture {
            tex,
            src: Rect { x: 0, y: 0, width: PICTURE_WIDTH, height: PICTURE_HEIGHT },
            dst,
            tint: Tint { r: tint, g: tint, b: tint },
        },
    });
}

/// A picture's read, drawn whole and opaque at the front of the 3D picture at its own brightness, the music paused
/// meanwhile (the draw of a picture the place keeps by its own read: the Door of Eclipse's locks).
pub fn draw_read_picture(w: &mut World, s: &mut Services<'_>, read: Option<u32>) {
    if let Some(tex) = read.and_then(|n| w.files.picture(n)) {
        draw_whole(s, tex, Blend::Opaque, NORMAL_LEVEL, Drawn::Quads);
    }
    w.sound.requests.music_flags |= MUSIC_PAUSE;
}

/// Cross-fades from one read picture to another by `alpha` (4.12): `from` opaque, darkened by `alpha` (subtracted),
/// then `to` added at `alpha`; the music paused meanwhile (the game's three passes, each drawn after the one before).
pub fn cross_fade_pictures(w: &mut World, s: &mut Services<'_>, from: Option<u32>, to: Option<u32>, alpha: i32) {
    let level = (alpha as i64 * NORMAL_LEVEL as i64 >> 12) as u8;
    if let Some(tex) = from.and_then(|n| w.files.picture(n)) {
        draw_whole(s, tex, Blend::Opaque, NORMAL_LEVEL, Drawn::Quads);
        draw_whole(s, tex, Blend::Subtract, level, Drawn::Quads);
    }
    if let Some(tex) = to.and_then(|n| w.files.picture(n)) {
        draw_whole(s, tex, Blend::Add, level, Drawn::Quads);
    }
    w.sound.requests.music_flags |= MUSIC_PAUSE;
}

/// Fades to black at `speed_out`, reads the still picture `file` meanwhile, and fades in on it at `speed_in`, drawing
/// it from then on (sub-steps 0-3).
pub fn fade_in_picture(w: &mut World, s: &mut Services<'_>, file: i32, speed_out: i32, speed_in: i32) {
    match w.states.play_steps[1] {
        step @ (0 | 1) => {
            if step == 0 {
                screen_fade(w, FADE_START, true, FADE_BLACK, speed_out, false);
                next_play_step_at(w, 1);
            }
            picture(w, s, PictureCommand::Auto, file, true);
        }
        2 => screen_fade(w, FADE_WAIT, true, FADE_BLACK, 0, true),
        _ => {
            draw_picture(w, s);
            screen_fade(w, FADE_AUTO, false, FADE_BLACK, speed_in, false);
        }
    }
}

/// Draws the still picture while fading to black at `speed_out` (sub-step 0), then fades back in on the game at
/// `speed_in` and moves the step on.
pub fn fade_out_picture(w: &mut World, s: &mut Services<'_>, speed_in: i32, speed_out: i32) {
    if w.states.play_steps[1] == 0 {
        draw_picture(w, s);
        screen_fade(w, FADE_AUTO, true, FADE_BLACK, speed_out, true);
        return;
    }
    screen_fade(w, FADE_START, false, FADE_BLACK, speed_in, false);
    next_play_step_at(w, 0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::messages::tests::message_world;
    use engine::draw2d::Canvas;

    /// One `update_borders` with fresh services: the canvas's draws at layer 4 and the hand-over's camera distance.
    fn borders_frame(w: &mut World) -> (Vec<Draw>, f32) {
        let mut pace = engine::pace::Pace::new();
        let mut loads = engine::loads::Loads::new(std::path::Path::new("/nonexistent"));
        let mut canvas = Canvas::new(crate::FIRST_SCREEN);
        let mut textures = engine::draw2d::Textures::new();
        let mut settings = engine::settings::Settings::open(std::path::Path::new("/nonexistent/settings.txt"));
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
        update_borders(w, &mut s);
        let draws = canvas.draws().into_iter().copied().collect();
        (draws, scene.camera.distance)
    }

    /// The borders sliding in over a second (136 a frame): the shade grows by the time step each frame, all in (4095)
    /// on the 31st, the step 18, 19, 20 on that frame, then 21 on the next; the camera's elevation the shade of the frame before; the camera's
    /// projection narrowed from 224 toward 377 by the shade (the view's and the hand-over's left to the camera's frame);
    /// two quads at layer 4, subtracted, the bottom first.
    #[test]
    fn borders_slide_in_over_a_second() {
        let mut w = message_world();
        show_borders(&mut w);
        let mut before = 0;
        let untouched = engine::scene::Camera::default().distance;
        for f in 1..=31 {
            let (draws, projection) = borders_frame(&mut w);
            let shade = (136 * f).min(ALL_IN);
            assert_eq!(w.events.borders.shade, shade, "frame {f}");
            assert_eq!(w.camera.elevation as i32, before, "frame {f}");
            // The camera's projection; the view and the hand-over keep theirs until the camera's frame gives it.
            let distance = 224 + (153 * shade >> 12);
            assert_eq!((w.camera.projection as i32, w.view.distance, projection), (distance, 224, untouched));
            assert_eq!(draws.len(), 2);
            let Shape::Shaded { corners: Corners::Four(c), rgb } = draws[0].shape else { panic!("a shaded quad") };
            assert_eq!((draws[0].layer, draws[0].blend, c[0].y, c[2].y), (4, Blend::Subtract, 224, 208), "bottom first");
            let inner = if shade == ALL_IN { 255 } else { (shade >> 5) as u8 };
            assert_eq!((rgb[0].r, rgb[2].r), ((shade >> 4) as u8, inner));
            let Shape::Shaded { corners: Corners::Four(c), .. } = draws[1].shape else { panic!("a shaded quad") };
            assert_eq!((c[0].y, c[2].y), (0, 16));
            before = shade;
            let step = if f == 31 { BORDERS_SHOWN } else { BORDERS_SLIDING_IN };
            assert_eq!(w.events.borders.step, step, "frame {f}");
        }
        assert!(!borders_shown(&w));
        let (draws, _) = borders_frame(&mut w);
        assert_eq!((w.events.borders.step, w.events.borders.shade, draws.len()), (BORDERS_ALL_IN, ALL_IN, 2));
        assert!(borders_shown(&w));
    }

    /// Step 20 (a map's code shows them at once): all in at once, step 21, the camera's projection 376; in a cutscene the
    /// projection is left alone; while the music is paused only the elevation is handed on.
    #[test]
    fn shown_at_once_and_held() {
        let mut w = message_world();
        w.events.borders.step = BORDERS_SHOWN;
        let untouched = engine::scene::Camera::default().distance;
        let (_, projection) = borders_frame(&mut w);
        assert_eq!((w.events.borders.shade, w.events.borders.step, w.camera.projection, projection), (ALL_IN, BORDERS_ALL_IN, 376, untouched));
        let mut w = message_world();
        w.events.borders.step = BORDERS_SHOWN;
        w.play.session_flags |= SESSION_CUTSCENE;
        let (draws, projection) = borders_frame(&mut w);
        assert_eq!((draws.len(), projection, w.view.distance, w.camera.projection), (2, untouched, 224, 0));
        w.sound.requests.music_flags |= MUSIC_PAUSE;
        w.events.borders.step = BORDERS_OUT_START;
        let (draws, _) = borders_frame(&mut w);
        assert_eq!((draws.len(), w.events.borders.step, w.camera.elevation), (0, BORDERS_OUT_START, ALL_IN as i16));
    }

    /// The event's picture as the game draws it: the picture command's (quads) dithered, a place's own draw of it
    /// (sprites: map5_s01's door panel) and a part of a picture (sprites: map3_s03's plates) not, the cross-fade's
    /// three passes and a kept read's whole picture (quads) dithered; each at the level asked for, then its own again.
    #[test]
    fn still_pictures_dithered_as_drawn() {
        let mut w = message_world();
        w.files.pictures.push((5, TexId(9)));
        w.events.pictures.first = Some(5);
        let dithers = |w: &mut World, draw: &dyn Fn(&mut World, &mut Services<'_>)| -> Vec<(bool, Blend, f32)> {
            let mut pace = engine::pace::Pace::new();
            let mut loads = engine::loads::Loads::new(std::path::Path::new("/nonexistent"));
            let mut canvas = Canvas::new(crate::FIRST_SCREEN);
            let mut textures = engine::draw2d::Textures::new();
            let mut settings = engine::settings::Settings::open(std::path::Path::new("/nonexistent/settings.txt"));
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
            draw(w, &mut s);
            canvas
                .draws()
                .into_iter()
                .map(|d| {
                    let Shape::Picture { tint, .. } = d.shape else { panic!("a picture") };
                    (d.dither, d.blend, tint.r)
                })
                .collect()
        };
        w.events.pictures.level = Some(64);
        assert_eq!(dithers(&mut w, &|w, s| draw_picture(w, s)), [(true, Blend::Opaque, 0.5)]);
        assert_eq!(dithers(&mut w, &|w, s| draw_picture(w, s)), [(true, Blend::Opaque, 1.0)]);
        w.events.pictures.level = Some(64);
        assert_eq!(dithers(&mut w, &|w, s| draw_picture_sprites(w, s)), [(false, Blend::Opaque, 0.5)]);
        assert_eq!(dithers(&mut w, &|w, s| draw_picture_sprites(w, s)), [(false, Blend::Opaque, 1.0)]);
        let part = Rect { x: 0, y: 0, width: 28, height: 28 };
        let drawn = dithers(&mut w, &|w, s| draw_picture_part(w, s, Some(5), part, 0, 0, Blend::Add, 128));
        assert_eq!(drawn, [(false, Blend::Add, 1.0)]);
        assert_eq!(dithers(&mut w, &|w, s| draw_read_picture(w, s, Some(5))), [(true, Blend::Opaque, 1.0)]);
        let passes = dithers(&mut w, &|w, s| cross_fade_pictures(w, s, Some(5), Some(5), 2048));
        assert_eq!(passes, [(true, Blend::Opaque, 1.0), (true, Blend::Subtract, 0.5), (true, Blend::Add, 0.5)]);
    }

    /// Sliding out to gone, then none: the cutscene's switch cleared.
    #[test]
    fn borders_slide_out() {
        let mut w = message_world();
        w.events.borders = Borders { step: BORDERS_SLIDING_OUT, shade: 200 };
        w.play.session_flags |= SESSION_CUTSCENE;
        borders_frame(&mut w);
        assert_eq!(w.events.borders, Borders { step: BORDERS_SLIDING_OUT, shade: 64 });
        let (draws, _) = borders_frame(&mut w);
        assert_eq!((w.events.borders, draws.len()), (Borders { step: BORDERS_GONE, shade: 0 }, 0));
        borders_frame(&mut w);
        assert_eq!((w.events.borders.step, w.play.session_flags & SESSION_CUTSCENE), (BORDERS_NONE, 0));
        assert!(borders_gone(&w));
    }

    /// The event's fades: a fade out to black continues the fade; the cutscene borders slide in and mark a cutscene;
    /// waiting moves the step on once they are all in.
    #[test]
    fn event_fades() {
        let mut w = message_world();
        screen_fade(&mut w, FADE_START, true, FADE_BLACK, 4096, false);
        assert_eq!((w.fade.status, w.fade.speed), (3, 4096));
        screen_fade(&mut w, FADE_AUTO, true, FADE_CUTSCENE_BORDERS, 0, false);
        assert_eq!((w.events.borders.step, w.play.session_flags & SESSION_CUTSCENE, w.states.play_steps[2]), (18, 8, 1));
        screen_fade(&mut w, FADE_AUTO, true, FADE_CUTSCENE_BORDERS, 0, false);
        assert_eq!(w.states.play_steps[0], 0);
        w.events.borders.step = BORDERS_ALL_IN;
        screen_fade(&mut w, FADE_AUTO, true, FADE_CUTSCENE_BORDERS, 0, false);
        assert_eq!(w.states.play_steps[0], 1);
    }
}
