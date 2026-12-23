// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! The screen's effects: the effect slots (the blood among them), the snow and rain, the lighter's flame and the motion
//! blur. Their rules run in the game's step; `hand_over` hands what they look like this step to the engine's scene,
//! reading the World only.

pub mod acid;
pub mod beams;
mod blur;
pub mod blood;
pub mod bolts;
pub mod ending;
pub mod glass;
pub mod glow;
pub mod fire;
pub mod flare;
pub mod gunfire;
pub mod lighter;
pub mod map_fx;
pub mod particles;
pub mod slime;
pub mod shine;
pub mod shimmer;
pub mod snow_maps;
pub mod slots;
pub mod steam;
pub mod water;

use engine::Services;
use engine::scene::{Blur, Feedback, Kept};

use crate::World;

pub use blood::{Blood, Who};
pub use lighter::{Lighter, read_flame};
pub use slots::{Slot, Slots};

/// The columns the game's heat maps (the endings' sparks, the shock's, the gathering light's: 41 cells of 8 pixels across
/// its whole screen) gain on each side so that a wide picture's light goes on to its sides (Widescreen), where it ended on
/// a straight upright edge: as many as the picture shows past the screen, and two, for the game's maps begin up to a cell
/// inside the screen and their outermost column is dimmer (the game's sum starts again there). Drawing alone: nothing but
/// their drawing reads the maps, and they ask the game for no random number. None with Widescreen off or on a 4:3 screen.
pub(crate) fn side_cells(w: &World) -> i32 {
    let extra = w.drawn_columns() - engine::picture::GAME_COLUMNS as i32;
    if extra <= 0 { 0 } else { (extra + 15) / 16 + 2 }
}

/// The kinds of the effects' ids in the scene (the game's own numbers for what its effects' draws are), each with the
/// slot or particle number: stable from step to step.
pub mod ids {
    pub const SNOW: u16 = 50;
    pub const RAIN: u16 = 51;
    pub const BLOOD: u16 = 52;
    pub const FLIES: u16 = 53;
    pub const BUGS: u16 = 54;
    pub const FLAME: u16 = 55;
    pub const GLASS: u16 = 56;
    pub const ACID: u16 = 57;
    pub const BOLT: u16 = 70;
    pub const BOLT_PIECE: u16 = 71;
    pub const STEAM: u16 = 60;
    pub const WATER_DROP: u16 = 61;
    pub const WATER_SPLASH: u16 = 66;
    pub const WATER_SHEET: u16 = 62;
    pub const WATER_GLOW: u16 = 63;
    pub const FIRE: u16 = 64;
    pub const SHINE: u16 = 65;
    pub const FLAUROS_GLOW: u16 = 91;
    pub const GLOW: u16 = 90;
    pub const GUNFIRE_FLASH: u16 = 72;
    pub const GUNFIRE_SMOKE: u16 = 73;
    pub const SLIME: u16 = 74;
    pub const DIRT: u16 = 75;
    pub const BURST: u16 = 76;
    pub const FLARE: u16 = 77;
    pub const SHIMMER: u16 = 78;
    pub const SEWER_SPLASH: u16 = 79;
    pub const SCREENS: u16 = 80;
    pub const BEAM: u16 = 81;
}

/// The kinds of effect that keep today's texels (engine::scene `Frame::today_texels`): every other kind takes its
/// texels as Version 1's drawing takes them, the nearest (docs/notes/hdr-study.md, cause 2). The owner's choice in SH
/// Studio's study (Nov 28): Version 1's for every kind of effect but the snow, the Hyper Blaster's beam and the ground's
/// cracks.
pub const TODAY_TEXELS: &[u16] = &[ids::SNOW, ids::BEAM, crate::maps::places::map6_s00::GROUND_ID];

/// The effects' state.
#[derive(Clone, Debug, Default)]
pub struct Effects {
    /// The motion blur asked this step: the step's tick and the game's colour the last picture is drawn in.
    pub blur: Option<(u32, u8)>,
    /// The trail asked this step: the step's tick, the floor of the rectangles laid with it (0: none), the grey the
    /// last picture is laid in (128: as it is) and whether this step's own picture is laid in its place.
    pub trail: Option<(u32, u8, u8, bool)>,
    /// The blurred picture asked: the step's tick.
    pub blurred: Option<u32>,
    /// The picture kept or the kept picture laid, asked this step: the step's tick and the level it is laid at (none:
    /// this step's picture is kept).
    pub kept: Option<(u32, Option<u8>)>,
    /// The picture lit over itself asked (the shine's: a light's slot, or a map's script before the effects' step): the
    /// step's tick.
    pub relit: Option<u32>,
    /// The effect slots every short effect of the map lives in, run by kind.
    pub slots: Slots,
    /// The blood: its pools and holders (decision BLOOD).
    pub blood: Blood,
    /// The snow and rain from frame to frame (decision PARTICLESRUN).
    pub particles: particles::Particles,
    /// The lighter's flame.
    pub lighter: Lighter,
    /// The breaking glass's panes and picture.
    pub glass: glass::Glass,
    /// Split Head's slime.
    pub slime: slime::Slime,
    /// The acid's pictures.
    pub acid: acid::Acid,
    /// The last fight's bolts, their bursts and the shock's burst of light.
    pub bolts: bolts::Bolts,
    /// The map's own effects: which of its systems run, its water, steam, fire and shine.
    pub map_fx: map_fx::MapFx,
    /// The endings' effects.
    pub ending: ending::Ending,
    /// The light's lens flare.
    pub flare: flare::Flare,
}

impl Effects {
    /// Every effect slot freed and the slots made `slots` many, the next slot the first; every pool of `pools` none
    /// and every holder free (effects.rs:402-412).
    pub fn reset_to(&mut self, slots: usize, pools: usize) {
        self.slots.reset_to(slots);
        self.blood.reset_pools(pools);
        self.blood.free_holders();
        self.map_fx.systems = 0;
    }
}

/// The effects' frame (the translation's gfx/fx/effects.rs:478-613): the reference point at Harry and the holders
/// moved, every slot run by its kind, the pools whose slot ended freed, and the flashlight turned off in gameplay
/// where it can't be used.
pub fn update(w: &mut World, s: &mut Services<'_>) {
    blood::take_pictures(w, s);
    lighter::take_picture(w, s);
    glass::take_picture(w, s);
    acid::take_pictures(w, s);
    bolts::take_pictures(w, s);
    map_fx::take_pictures(w, s);
    let frame = slots::begin(w);
    slots::step(w, &frame);
    slime::sound_splats(w, s);
    // The light's shine on water is the step's only where the world is drawn (`flare::place`).
    water::begin_shine(w);
    if w.environment.no_flashlight && w.states.play_state == crate::PlayState::Gameplay {
        w.environment.flashlight_off(&mut w.save.item_toggles);
    }
}

/// The motion blur (Version 1's gfx/display.rs:406-441): the last picture shown drawn again behind the world
/// (decision BLURAT), in the game's darker colour on every `every`-th real frame (the count of real frames run, as
/// the original's count of them); asked once this step. Always false.
pub fn motion_blur(w: &mut World, _s: &mut Services<'_>, every: i32) -> bool {
    w.effects.blur = Some((w.clock.ticks, blur::level(w.clock.passed, every)));
    false
}

/// The trail (Version 1's draw_trail, one drawing the game keeps a copy of in each place that leaves one:
/// maps/map7_s03.rs:1725, called by map7_s03's Dahlia striking Cybil and map7_s02's Bloodsucker, scenes.rs:758;
/// map7_s00.rs:465, the elevator's; map4_s03.rs:1263, the room of screens): the picture just shown laid at half over
/// the new one, asked once this step. `floor`: the grey of the rectangles map7_s00's copy lays first (0: none).
pub fn draw_trail(w: &mut World, floor: u8) {
    draw_trail_in(w, floor, 128, false);
}

/// The trail of the lighthouse's beam (Version 1's maps/map6_s02.rs draw_light, its copy of the drawing): the picture
/// laid back in the game's grey `level` of 128; `own`: on the step of a camera cut the game lays the picture it is
/// drawing over itself, the last one being of the view before.
pub fn draw_trail_in(w: &mut World, floor: u8, level: u8, own: bool) {
    w.effects.trail = Some((w.clock.ticks, floor, level, own));
}

/// This step's picture kept (Version 1's maps/map7_s02/scenes.rs:1080 draw_into_hidden_area, the hidden room's: the
/// frame as the step drew it, kept aside), asked once this step.
pub fn keep_picture(w: &mut World) {
    w.effects.kept = Some((w.clock.ticks, None));
}

/// The kept picture laid over this step's at `level` of 128 (Version 1's scenes.rs:1138 draw_hidden_picture: this
/// step's picture taken off itself at the level and the kept one added at it, so the level's share of the kept
/// picture and the rest of this step's; its third pair of sprites is the trail, asked apart), asked once this step.
pub fn lay_kept_picture(w: &mut World, level: u8) {
    w.effects.kept = Some((w.clock.ticks, Some(level)));
}

/// The blurred picture (Version 1's maps/mod.rs:525 draw_blurred, called on every step of map3_s02's vision,
/// map3_s02.rs:138, and of map4_s04's first Lisa scene, map4_s04.rs:150): the 3D picture laid back over itself a pixel
/// each way, asked once this step.
pub fn draw_blurred(w: &mut World) {
    w.effects.blurred = Some(w.clock.ticks);
}

/// The effects Version 1 links before Harry, handed over in its order: the lighter's flame (the last of the
/// environment's step), then the snow and rain and the map's own (map0_s00's flies and bugs: its particles' step), the
/// player's step before the characters are drawn, his weapon's beam with it (reference/v1/native/src/core/
/// game_states.rs:150-158). Each only on the step whose rules ran it; it only reads the World.
pub fn hand_over_before_characters(w: &World, s: &mut Services<'_>) {
    let scene = &mut *s.scene;
    lighter::hand_over(w, scene);
    particles::hand_over(w, scene);
    crate::maps::hand_over(w, scene);
    beams::hand_over(w, scene);
}

/// The rest of the effects, handed over after the characters as Version 1 links its effects' step after them
/// (game_states.rs:169): the effect slots (the blood, the glass), the bolts, the dirt, the motion blur and the frame's
/// other operations (the trail, the softened picture, the kept picture, the picture lit over itself). Each only on the
/// step whose rules ran it; it only reads the World.
pub fn hand_over(w: &World, s: &mut Services<'_>) {
    let scene = &mut *s.scene;
    slots::hand_over(w, scene);
    bolts::hand_over(w, scene);
    crate::chars::twinfeeler::dirt::hand_over(w, scene);
    if let Some((tick, level)) = w.effects.blur
        && tick == w.clock.ticks
    {
        scene.blur = Some(Blur { level });
    }
    // The trail: what the last step's fade took off the picture it left darkens what is laid back, the game's
    // read-back having got that black too.
    if let Some((tick, floor, level, own)) = w.effects.trail
        && tick == w.clock.ticks
    {
        scene.feedback = Some(Feedback { darkened: (w.fade.previous_progress >> 4) as u8, floor, level, own });
    }
    if w.effects.blurred == Some(w.clock.ticks) {
        scene.softened = true;
    }
    shine::hand_over_picture_lit(w, scene);
    if let Some((tick, level)) = w.effects.kept
        && tick == w.clock.ticks
    {
        scene.kept = Some(level.map_or(Kept::Keep, |level| Kept::Lay { level }));
    }
}

/// The effects Version 1 links after the world, among its screen effects (gfx/env.rs `draw_screen_effects`, after
/// the chunks, gfx/world.rs:41): the light's reflection in the water and its ring (gfx/fx/flare.rs), only on the step
/// whose rules ran the effects; then the lens flare, which the main loop links after the frame (`flare`). It only reads
/// the World.
pub fn hand_over_after_world(w: &World, s: &mut Services<'_>) {
    if let Some((tick, f)) = &w.effects.slots.shown
        && *tick == w.clock.ticks
    {
        water::hand_over_shine(w, f, s.scene);
    }
    flare::hand_over(w, s.scene);
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::draw2d::Canvas;

    fn with_services<R>(f: impl FnOnce(&mut Services<'_>) -> R) -> R {
        let mut pace = engine::pace::Pace::new();
        let mut loads = engine::loads::Loads::new(std::path::Path::new("/nonexistent"));
        let mut canvas = Canvas::new(crate::FIRST_SCREEN);
        let mut textures = engine::draw2d::Textures::new();
        let mut settings = engine::settings::Settings::open(std::path::Path::new("/nonexistent/settings.txt"));
        let mut saves = engine::save_files::Saves::none();
        let mut scene = engine::scene::Frame::default();
        let mut services = Services {
            pace: &mut pace,
            loads: &mut loads,
            canvas: &mut canvas,
            textures: &mut textures,
            scene: &mut scene,
            mixer: None,
            settings: &mut settings,
            saves: &mut saves,
        };
        f(&mut services)
    }

    /// The blur's colour this step, as the hand-over gives it.
    fn level(w: &World, s: &mut Services<'_>) -> Option<u8> {
        s.scene.clear();
        hand_over(w, s);
        s.scene.blur.map(|b| b.level)
    }

    #[test]
    fn blur_by_frame() {
        with_services(|s| {
            let mut w = World::default();
            // One frame a pass, every second frame darker (the loading screen's motion_blur(2)): frames 1, 2, 3, 4.
            let mut seen = Vec::new();
            for _ in 0..4 {
                crate::clock::frame_passed(&mut w, 1);
                w.clock.ticks += 1;
                assert!(!motion_blur(&mut w, s, 2));
                seen.push(level(&w, s).expect("asked this step"));
            }
            assert_eq!(seen, [128, 127, 128, 127]);
            // A pass that took two frames keeps the parity of the real frames: frame 6, darker.
            crate::clock::frame_passed(&mut w, 2);
            w.clock.ticks += 1;
            motion_blur(&mut w, s, 2);
            assert_eq!(level(&w, s), Some(127));
            // motion_blur(1), the room change's: darker on every frame.
            crate::clock::frame_passed(&mut w, 1);
            w.clock.ticks += 1;
            motion_blur(&mut w, s, 1);
            assert_eq!(level(&w, s), Some(127));
            // A step that asks for none: none handed over.
            w.clock.ticks += 1;
            assert_eq!(level(&w, s), None);
        });
    }

    /// The trail and the blurred picture are handed over on the step that asked them and on no other; the trail with
    /// its floor and what the last step's fade took off.
    #[test]
    fn the_trail_and_the_blurred_picture_on_the_step_asked() {
        with_services(|s| {
            let mut w = World::default();
            w.clock.ticks = 5;
            w.fade.previous_progress = 2048;
            draw_trail(&mut w, 12);
            draw_blurred(&mut w);
            hand_over(&w, s);
            assert_eq!(s.scene.feedback, Some(Feedback { darkened: 128, floor: 12, level: 128, own: false }));
            assert!(s.scene.softened);
            assert_eq!(s.scene.blur, None, "the trail is not the motion blur");
            s.scene.clear();
            w.clock.ticks = 6;
            hand_over(&w, s);
            assert_eq!((s.scene.feedback, s.scene.softened), (None, false));
        });
    }

    /// The kept picture: kept on the step that asks, laid at its level on the step that asks, on no other.
    #[test]
    fn the_kept_picture_on_the_step_asked() {
        with_services(|s| {
            let mut w = World::default();
            w.clock.ticks = 5;
            keep_picture(&mut w);
            hand_over(&w, s);
            assert_eq!(s.scene.kept, Some(Kept::Keep));
            s.scene.clear();
            w.clock.ticks = 6;
            hand_over(&w, s);
            assert_eq!(s.scene.kept, None);
            lay_kept_picture(&mut w, 96);
            hand_over(&w, s);
            assert_eq!(s.scene.kept, Some(Kept::Lay { level: 96 }));
        });
    }
}
