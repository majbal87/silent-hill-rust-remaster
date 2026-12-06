// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! What is really 2D: text, menus, fades, logos, pictures, the title's mist, the cutscene borders, movies and the boot
//! screen. The game adds its 2D draws to a `Canvas` each frame; the renderer draws them over the 3D scene. Everything
//! 3D (rooms, models, characters, effects) goes through `scene` instead.
//!
//! A canvas's places are in the coordinate space of its `Screen` (320x224, 640x448 or 320x448, as the game's states
//! choose): never a display mode. The renderer maps that space onto the window at its real size, aspect kept.
//!
//! Order: a draw's `layer` orders the 2D draws as ordinary UI order (0 is in front; the game uses 0 to 15 for its
//! overlays, 16 for pictures and `u16::MAX` for clears). Within one layer, a later draw paints over an earlier one
//! (`Canvas::painting_order`). The depth buffer plays no part in 2D.
//!
//! Pictures are added to `Textures` once and named by `TexId`; the renderer takes the changes (`take_changes`) and
//! uploads each picture once. A draw carries the game's own flags (its blend, whether the game dithers it); how they
//! are shown is the renderer's.

use std::collections::HashMap;

pub use crate::scene::Blend;

/// The coordinate space of a state's 2D draws, in its own whole units (the game's: 320x224, 640x448, 320x448).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Screen {
    pub width: u32,
    pub height: u32,
}

/// A place on the canvas, from its top left, in the screen's units.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// An area: its top left and its size, in the screen's units (or a picture's texels, as a picture's source).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// A colour, the game's bytes (255 = full). The default is black.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// A picture's multiplier per channel: the game's byte / 128, so 1.0 is the picture as it is and up to almost 2.0
/// brightens it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tint {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

impl Tint {
    /// The picture as it is.
    pub const NONE: Tint = Tint { r: 1.0, g: 1.0, b: 1.0 };
}

impl Default for Tint {
    fn default() -> Tint {
        Tint::NONE
    }
}

/// The game's own tag on a draw (its text, its fade, each menu part), so the game's draws can be found by what they
/// are. The numbers are the game's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DrawKind(pub u16);

/// A 2D picture added to `Textures`. 0 is never handed out (the game's "no picture").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TexId(pub u32);

/// A picture's texels' alpha, as the disc reader writes them: `CLEAR` never drawn, `SEE_THROUGH` blended by the
/// draw's blend, `SOLID` drawn as it is.
pub struct Texel;

impl Texel {
    pub const CLEAR: u8 = 0;
    pub const SEE_THROUGH: u8 = 128;
    pub const SOLID: u8 = 255;
}

/// A picture: `width` x `height` texels, row by row from the top left, each [r, g, b, alpha] (alpha as `Texel`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub texels: Vec<[u8; 4]>,
}

/// A flat or shaded shape's corners: a triangle, or four corners in the order top left, top right, bottom left,
/// bottom right (two triangles: the first three, then the last three).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Corners {
    Three([Point; 3]),
    Four([Point; 4]),
}

/// What a 2D draw paints. `Fill`: an area of one colour. `Picture`: the picture's `src` texels on the four `dst`
/// corners (top left, top right, bottom left, bottom right), tinted. `Flat`: corners of one colour. `Shaded`: a colour
/// per corner, blended across (a triangle ignores the fourth). `Line`: one unit wide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Fill { rect: Rect, rgb: Rgb },
    Picture { tex: TexId, src: Rect, dst: [Point; 4], tint: Tint },
    Flat { corners: Corners, rgb: Rgb },
    Shaded { corners: Corners, rgb: [Rgb; 4] },
    Line { from: Point, to: Point, rgb: Rgb },
    /// The picture's `src` texels on the area `at` (x, y, width, height) of `plane`, in perspective, tinted.
    OnPlane { tex: TexId, src: Rect, plane: Plane, at: [f32; 4], tint: Tint },
}

/// A flat plane seen in perspective (the UFO ending's staff roll). A point (x, y) of the plane stands at
/// `origin + x * x_axis + y * y_axis` before the eye: across and down from the screen's centre, in the canvas's units,
/// and how far ahead. The eye is `distance` units behind the screen. The card does the perspective, with the
/// corners' depth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub origin: [f32; 3],
    pub x_axis: [f32; 3],
    pub y_axis: [f32; 3],
    pub distance: f32,
}

/// One 2D draw: its layer (0 in front), how it meets what is behind (`Blend`), whether the game dithers it, the
/// game's tag, and its shape. `dither` is the game's dither as the draw meets it: a fill and a shape of one colour are
/// never dithered whatever it says; a picture is dithered where it says so, so a picture the game draws raw or as a
/// rectangle (never dithered) says false, and one it draws as a tinted shape with its dither on (tint 128 included)
/// says true.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Draw {
    pub layer: u16,
    pub blend: Blend,
    pub dither: bool,
    pub kind: DrawKind,
    pub shape: Shape,
}

/// What a frame's picture shows, as HDR lifts it (engine::hdr `SCREENS`): play (the 3D world, its text lifted by
/// itself), or a 2D screen of the game's: a menu, a close-up (a still picture over the game), the item screen, the
/// paper map, a movie, a logo or tip (the boot's, the game over's, the credits); or a screen of the app's own over the
/// game (the Brightness screen's rows, the Graphics & Music page), which HDR leaves as today's picture (Version 1's).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Shows {
    #[default]
    Play,
    Menu,
    CloseUp,
    Item,
    Map,
    Movie,
    Logo,
    Covered,
}

impl Shows {
    /// Its place in engine::hdr `SCREENS` (none: play).
    pub fn screen(self) -> Option<usize> {
        match self {
            Shows::Play => None,
            Shows::Menu => Some(0),
            Shows::CloseUp => Some(1),
            Shows::Item => Some(2),
            Shows::Map => Some(3),
            Shows::Movie => Some(4),
            Shows::Logo => Some(5),
            Shows::Covered => None,
        }
    }
}

/// The frame's 2D draws, in the coordinate space of its screen; what the picture shows (`Shows`, the game's say each
/// step), which 2D screen it is (`screen_name`: HDR's values of one screen, engine::hdr `ProfileLook::lifts`) and which
/// of its draws are the game's text (the game's tag for its glyphs) and its Brightness Level's grey (`grey`); which of
/// its draws are a light the game draws as its own layer (`add_light`); and the pieces of other scenes laid on the
/// finished picture (`views`).
#[derive(Clone, Debug, PartialEq)]
pub struct Canvas {
    screen: Screen,
    draws: Vec<Draw>,
    /// The draws that are a light (`add_light`): each one's place in `draws` and HDR's name for its kind of light.
    lights: Vec<(usize, &'static str)>,
    /// The draws that are a light drawn plainly, not HDR's (`add_plain_light`): each one's place and its kind.
    plain_lights: Vec<(usize, &'static str)>,
    pub shows: Shows,
    pub screen_name: Option<String>,
    pub text: Option<DrawKind>,
    /// The game's tag for the Brightness Level's grey it adds over the world in the dark places: under HDR a pixel
    /// stays what it was under it (the world's surface, the game's text), as Version 1's Brightness quad changes
    /// neither mark.
    pub grey: Option<DrawKind>,
    /// The game's tag for its pictures of full colour (the Controller Config's controller, the owner's Nov 26): each
    /// texel is the draw's own colour, written as a shaded shape's (its 8 bits, the Color Look's jitter on it where the
    /// draw is dithered), not a picture of the console's 5-bit colours.
    pub full_colour: Option<DrawKind>,
    pub views: Vec<View>,
}

/// A piece of another scene laid on the finished picture, drawn by itself as play shows it (the Brightness screen's
/// small pictures: the app makes the scenes, the game names them): which scene (the game's number), the piece of that
/// scene's screen (its own pixels), where it goes on this canvas's screen, the game's Brightness Level it is shown at,
/// and the screen's fade over it (its level, 0-255, and whether to white).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub scene: u8,
    pub src: Rect,
    pub dst: Rect,
    pub level: u8,
    pub fade: (u8, bool),
}

impl Canvas {
    /// An empty canvas on `screen`.
    pub fn new(screen: Screen) -> Canvas {
        Canvas { screen, draws: Vec::new(), lights: Vec::new(), plain_lights: Vec::new(), shows: Shows::Play, screen_name: None, text: None, grey: None, full_colour: None, views: Vec::new() }
    }

    /// The coordinate space of the draws.
    pub fn screen(&self) -> Screen {
        self.screen
    }

    /// From now on the draws are in `screen`'s coordinate space (kept across frames).
    pub fn set_screen(&mut self, screen: Screen) {
        self.screen = screen;
    }

    pub fn add(&mut self, draw: Draw) {
        self.draws.push(draw);
    }

    /// A draw added that is a light the game draws as its own layer over the picture (the Flauros' glow, the lock's
    /// lit disc, the last fight's beams), by HDR's name for that kind of light (engine::hdr `KINDS`): drawn as any
    /// draw; HDR shows what an added one puts into the picture 1 + its kind's Glow times.
    pub fn add_light(&mut self, draw: Draw, kind: &'static str) {
        self.lights.push((self.draws.len(), kind));
        self.draws.push(draw);
    }

    /// The frame's draws that are lights: each one's place in `draws` and its kind, in the order added.
    pub fn lights(&self) -> &[(usize, &'static str)] {
        &self.lights
    }

    /// A draw added that is a light by Version 1's rule (one of its light layers) but drawn plainly, not as HDR's light
    /// (the last fight's beams: the owner's look kept, Nov 22), by its kind (engine::hdr `KINDS`): drawn as any draw,
    /// HDR does not take it; the effects' area takes it as it takes the 2D lights (gpu canvas.rs `AREA_LIGHT`), unless
    /// its kind keeps today's drawing (engine::scene `Frame::dots_kept_today`).
    pub fn add_plain_light(&mut self, draw: Draw, kind: &'static str) {
        self.plain_lights.push((self.draws.len(), kind));
        self.draws.push(draw);
    }

    /// The frame's draws that are lights drawn plainly (`add_plain_light`): each one's place and its kind.
    pub fn plain_lights(&self) -> &[(usize, &'static str)] {
        &self.plain_lights
    }

    /// The frame's draws in the order added.
    pub fn draws(&self) -> &[Draw] {
        &self.draws
    }

    /// The draws added after the first `len` taken off and given back, in the order added (none past the end).
    pub fn take_from(&mut self, len: usize) -> Vec<Draw> {
        self.lights.retain(|(i, _)| *i < len);
        self.plain_lights.retain(|(i, _)| *i < len);
        self.draws.split_off(len.min(self.draws.len()))
    }

    /// The draws as they are painted: the back layer first, and within a layer in the order added.
    pub fn painting_order(&self) -> Vec<&Draw> {
        let mut order: Vec<&Draw> = self.draws.iter().collect();
        order.sort_by_key(|d| std::cmp::Reverse(d.layer));
        order
    }

    /// `painting_order`, each draw with the kind of light it is (none: not a light).
    pub fn painting_order_with_lights(&self) -> Vec<(&Draw, Option<&'static str>)> {
        let mut lights = self.lights.iter().peekable();
        let mut order: Vec<(&Draw, Option<&'static str>)> =
            self.draws.iter().enumerate().map(|(i, d)| (d, lights.next_if(|(at, _)| *at == i).map(|(_, kind)| *kind))).collect();
        order.sort_by_key(|(d, _)| std::cmp::Reverse(d.layer));
        order
    }

    /// `painting_order`, each draw with the kind of light it is (none: not a light) and whether HDR takes it (true:
    /// `add_light`; false: drawn plainly, `add_plain_light`).
    pub fn painting_order_with_kinds(&self) -> Vec<(&Draw, Option<(&'static str, bool)>)> {
        let mut lights = self.lights.iter().peekable();
        let mut plain = self.plain_lights.iter().peekable();
        let mut order: Vec<(&Draw, Option<(&'static str, bool)>)> = self
            .draws
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let hdr = lights.next_if(|(at, _)| *at == i).map(|(_, kind)| (*kind, true));
                let plainly = plain.next_if(|(at, _)| *at == i).map(|(_, kind)| (*kind, false));
                (d, hdr.or(plainly))
            })
            .collect();
        order.sort_by_key(|(d, _)| std::cmp::Reverse(d.layer));
        order
    }

    /// A new frame: no draws and no views, showing play; the screen and the text's tag are kept.
    pub fn begin(&mut self) {
        self.draws.clear();
        self.lights.clear();
        self.plain_lights.clear();
        self.views.clear();
        self.shows = Shows::Play;
    }
}

/// A change to the pictures for the renderer: a picture added (upload it once) or removed (let it go).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextureChange {
    Added(TexId),
    Removed(TexId),
}

/// The 2D pictures by id. Ids are handed out from 1 up and never reused.
#[derive(Clone, Debug, Default)]
pub struct Textures {
    pictures: HashMap<TexId, Picture>,
    /// The finer pictures' detail (`add_finer`): fine texels across and down per texel of the game's.
    details: HashMap<TexId, [u32; 2]>,
    last: u32,
    changes: Vec<TextureChange>,
}

impl Textures {
    pub fn new() -> Textures {
        Textures::default()
    }

    /// `picture` kept under a new id.
    pub fn add(&mut self, picture: Picture) -> TexId {
        self.last += 1;
        let id = TexId(self.last);
        self.pictures.insert(id, picture);
        self.changes.push(TextureChange::Added(id));
        id
    }

    /// A finer picture standing in for one of the game's: `detail` of its texels across and down to each texel of the
    /// game's, so a draw names its `src` in the game's texels and the card reads the finer texel under each pixel.
    pub fn add_finer(&mut self, picture: Picture, detail: [u32; 2]) -> TexId {
        let id = self.add(picture);
        self.details.insert(id, detail.map(|d| d.max(1)));
        id
    }

    /// Picture `id`'s detail: its texels across and down to each of the game's (1, 1 but for a finer picture).
    pub fn detail(&self, id: TexId) -> [u32; 2] {
        self.details.get(&id).copied().unwrap_or([1, 1])
    }

    /// Picture `id` let go (nothing for an id not kept). One added and let go before the renderer looked is never
    /// seen by it.
    pub fn remove(&mut self, id: TexId) {
        if self.pictures.remove(&id).is_none() {
            return;
        }
        self.details.remove(&id);
        match self.changes.iter().position(|c| *c == TextureChange::Added(id)) {
            Some(at) => {
                self.changes.remove(at);
            }
            None => self.changes.push(TextureChange::Removed(id)),
        }
    }

    pub fn get(&self, id: TexId) -> Option<&Picture> {
        self.pictures.get(&id)
    }

    /// The pictures kept now.
    pub fn len(&self) -> usize {
        self.pictures.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pictures.is_empty()
    }

    /// The changes since the renderer last took them, in the order made.
    pub fn take_changes(&mut self) -> Vec<TextureChange> {
        std::mem::take(&mut self.changes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Screen = Screen { width: 320, height: 224 };

    fn fill(layer: u16, kind: u16) -> Draw {
        let shape = Shape::Fill { rect: Rect { x: 0, y: 0, width: 4, height: 4 }, rgb: Rgb::default() };
        Draw { layer, blend: Blend::Opaque, dither: false, kind: DrawKind(kind), shape }
    }

    fn picture(n: usize) -> Picture {
        Picture { width: n as u32, height: 1, texels: vec![[0, 0, 0, Texel::SOLID]; n] }
    }

    #[test]
    fn begin_clears_the_frame_and_keeps_the_screen() {
        let mut canvas = Canvas::new(SCREEN);
        canvas.set_screen(Screen { width: 640, height: 448 });
        canvas.add(fill(16, 1));
        assert_eq!(canvas.draws().len(), 1);
        canvas.begin();
        assert_eq!(canvas.draws().len(), 0);
        assert_eq!(canvas.screen(), Screen { width: 640, height: 448 });
    }

    /// A draw added as a light is drawn as any draw, and known as its kind of light in the painting order; taking the
    /// draws from a point takes their lights, and `begin` clears them.
    #[test]
    fn a_draw_added_as_a_light_is_known_by_its_kind() {
        let mut canvas = Canvas::new(SCREEN);
        canvas.add(fill(6, 1));
        canvas.add_light(fill(16, 2), "lock");
        canvas.add_light(fill(6, 3), "flauros");
        assert_eq!(canvas.lights(), [(1, "lock"), (2, "flauros")]);
        let order: Vec<(u16, Option<&str>)> = canvas.painting_order_with_lights().iter().map(|(d, l)| (d.kind.0, *l)).collect();
        assert_eq!(order, [(2, Some("lock")), (1, None), (3, Some("flauros"))]);
        assert_eq!(canvas.painting_order().iter().map(|d| d.kind.0).collect::<Vec<_>>(), [2, 1, 3]);
        assert_eq!(canvas.take_from(2).len(), 1);
        assert_eq!(canvas.lights(), [(1, "lock")]);
        canvas.begin();
        assert!(canvas.lights().is_empty());
    }

    /// A light drawn plainly is no light of HDR's (`lights`), but is known by its kind in the painting order with the
    /// kinds, beside HDR's own; taking the draws from a point takes it, and `begin` clears it.
    #[test]
    fn a_light_drawn_plainly_is_known_by_its_kind_but_not_hdrs() {
        let mut canvas = Canvas::new(SCREEN);
        canvas.add(fill(6, 1));
        canvas.add_plain_light(fill(16, 2), "boss-halo");
        canvas.add_light(fill(6, 3), "boss-halo");
        assert_eq!(canvas.lights(), [(2, "boss-halo")]);
        assert_eq!(canvas.plain_lights(), [(1, "boss-halo")]);
        let order: Vec<(u16, Option<(&str, bool)>)> = canvas.painting_order_with_kinds().iter().map(|(d, l)| (d.kind.0, *l)).collect();
        assert_eq!(order, [(2, Some(("boss-halo", false))), (1, None), (3, Some(("boss-halo", true)))]);
        assert_eq!(canvas.take_from(1).len(), 2);
        assert!(canvas.plain_lights().is_empty() && canvas.lights().is_empty());
        canvas.add_plain_light(fill(16, 2), "boss-halo");
        canvas.begin();
        assert!(canvas.plain_lights().is_empty());
    }

    #[test]
    fn the_back_layer_is_painted_first_and_later_draws_over_earlier() {
        let mut canvas = Canvas::new(SCREEN);
        for (layer, kind) in [(6, 1), (u16::MAX, 2), (16, 3), (6, 4), (0, 5)] {
            canvas.add(fill(layer, kind));
        }
        let kinds: Vec<u16> = canvas.painting_order().iter().map(|d| d.kind.0).collect();
        assert_eq!(kinds, [2, 3, 1, 4, 5]);
        // The order added is kept as it was.
        assert_eq!(canvas.draws().iter().map(|d| d.kind.0).collect::<Vec<_>>(), [1, 2, 3, 4, 5]);
    }

    #[test]
    fn textures_hand_out_new_ids_and_tell_the_renderer_once() {
        let mut textures = Textures::new();
        let a = textures.add(picture(1));
        let b = textures.add(picture(2));
        assert_eq!((a, b), (TexId(1), TexId(2)));
        assert_eq!(textures.get(b).unwrap().width, 2);
        assert_eq!(textures.take_changes(), [TextureChange::Added(a), TextureChange::Added(b)]);
        textures.remove(a);
        let c = textures.add(picture(3));
        textures.remove(c);
        textures.remove(TexId(99));
        assert_eq!(textures.take_changes(), [TextureChange::Removed(a)], "c came and went unseen");
        assert_eq!((textures.len(), textures.get(a), c), (1, None, TexId(3)), "ids never reused");
        assert!(textures.take_changes().is_empty());
    }

    #[test]
    fn tint_none_is_the_picture_as_it_is() {
        assert_eq!(Tint::default(), Tint { r: 1.0, g: 1.0, b: 1.0 });
        assert_eq!(Rgb::default(), Rgb { r: 0, g: 0, b: 0 });
    }
}
