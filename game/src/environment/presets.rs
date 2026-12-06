// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The light presets the rules choose and blend (the game's rules, as V1 and V2 gfx/env.rs hold them): a map
//! sets its look from two presets, one for the flashlight off and one for it on (the same one twice: no flashlight
//! there). Each step the look is blended between the two by how far the flashlight has faded in, and a map's code can
//! fade from the old presets to new ones as one of its values goes from one number to another (the transition).
//! The flashlight's on, off and toggle, the light's attachment on Harry, the particles' colours.

use crate::maths::{Vector, lerp};
use crate::records::tables3d::{LightTables, Preset};

/// A preset's flags: dark, the flashlight allowed, the brightness on, the lighter, the lens flare on.
pub const DARK: u8 = 1;
pub const FLASHLIGHT_ALLOWED: u8 = 2;
pub const BRIGHTNESS_ON: u8 = 4;
pub const USE_LIGHTER: u8 = 8;
pub const LENS_FLARE_ON: u8 = 16;

/// The preset of a sudden flash in the dark (a weapon fired).
pub const FLASH_PRESET: i32 = 8;

/// The save's item toggle: the flashlight is off.
pub const FLASHLIGHT_OFF: u32 = 2;

/// Harry's bones the light hangs on: his root and his torso.
const ROOT: usize = 0;
const TORSO: usize = 1;

/// A preset as a step uses it: the preset, the lens flare's and the brightness's strength (4096ths: 0 or 4096 from the
/// preset's flags, then blended), the fog's distance (4096ths of a metre).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lighting {
    pub preset: Preset,
    pub lens_flare: i16,
    pub brightness: i16,
    pub fog_distance: i32,
}

impl Lighting {
    /// The preset `preset`, its brightness and lens flare at full strength or none by its flags, its fog distance by
    /// its fog mode (0, 1, 3: the preset's; 2: none; another mode leaves it as it was).
    pub fn set(&mut self, preset: &Preset) {
        self.preset = preset.clone();
        self.brightness = if preset.flags & BRIGHTNESS_ON != 0 { 4096 } else { 0 };
        self.lens_flare = if preset.flags & LENS_FLARE_ON != 0 { 4096 } else { 0 };
        match preset.fog_mode {
            0 | 1 | 3 => self.fog_distance = preset.fog_distance,
            2 => self.fog_distance = 0,
            _ => {}
        }
    }
}

/// A transition from the presets before to the chosen ones, as the map's value goes from `from` to `to`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Transition {
    pub from: i32,
    pub to: i32,
}

/// Where the light is: its strength (4096ths), the bone of Harry's it is placed on (none: in the world), the bone its
/// direction turns with (none: as it is), its place on that bone or in the world (4096ths of a metre) and its turn
/// (pitch, yaw, roll; 4096 a turn). A map's code may move it (a cutscene's spotlight).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Attachment {
    pub strength: i16,
    pub bone: Option<usize>,
    pub turn_bone: Option<usize>,
    pub place: Vector,
    pub angles: [i16; 3],
}

impl Attachment {
    /// On Harry's chest at full strength, pointing a little down, turning with his root: the flashlight.
    pub fn on_chest() -> Attachment {
        Attachment::on(TORSO, [-327, -1146, 491], -170)
    }

    /// Behind and above Harry at full strength, pointing a little up: the loading screen's spotlight.
    pub fn for_loading_screen() -> Attachment {
        Attachment::on(ROOT, [0, -819, -8192], 113)
    }

    /// At full strength on Harry's bone `bone` at `place`, pitched by `pitch`, turning with his root.
    fn on(bone: usize, place: Vector, pitch: i16) -> Attachment {
        Attachment { strength: 4096, bone: Some(bone), turn_bone: Some(ROOT), place, angles: [pitch, 0, 0] }
    }
}

/// The environment's state: the transition, a flash this step, the flashlight (on, unusable here, how far it has
/// faded in, 4096ths), the lightings (blended now for the flashlight off and on, the chosen presets', the ones the
/// transition began from, the step's), and where the light is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Environment {
    pub transition: Option<Transition>,
    pub flash: bool,
    /// The step's light is the flash's (a weapon fired in the dark): what HDR calls the gunfire's flash.
    pub flash_lit: bool,
    /// The lens flare hidden by a place's script (its own hide and show), until a script shows it again.
    pub flare_off: bool,
    pub flashlight_on: bool,
    pub no_flashlight: bool,
    pub flashlight_fade: i16,
    pub blended: [Lighting; 2],
    pub chosen: [Lighting; 2],
    pub before: [Lighting; 2],
    pub current: Lighting,
    pub attachment: Attachment,
}

impl Environment {
    /// Changes to presets `off` and `on` (flashlight off and on) of the tables, fading from the ones blended now as the
    /// map's value goes along `transition` (none: at once). A preset past the table is a blank one.
    pub fn change_presets(&mut self, tables: &LightTables, off: i32, on: i32, transition: Option<Transition>) {
        let preset = |i: i32| usize::try_from(i).ok().and_then(|i| tables.presets.get(i)).cloned().unwrap_or_default();
        self.change_to(&preset(off), &preset(on), off == on, transition);
    }

    /// Changes to the presets `off` and `on`: the same one twice (`same`) means no flashlight here. The blended
    /// lightings become the ones the transition starts from.
    pub fn change_to(&mut self, off: &Preset, on: &Preset, same: bool, transition: Option<Transition>) {
        self.no_flashlight = same;
        self.transition = transition;
        self.before = self.blended.clone();
        self.chosen[0].set(off);
        self.chosen[1].set(on);
    }

    /// Turns the flashlight on, and keeps it so in the save's item toggles.
    pub fn flashlight_on(&mut self, item_toggles: &mut u32) {
        self.flashlight_on = true;
        *item_toggles &= !FLASHLIGHT_OFF;
    }

    /// Turns the flashlight off, and keeps it so in the save's item toggles.
    pub fn flashlight_off(&mut self, item_toggles: &mut u32) {
        self.flashlight_on = false;
        *item_toggles |= FLASHLIGHT_OFF;
    }

    /// Turns the flashlight on or off, and keeps it so in the save's item toggles.
    pub fn toggle_flashlight(&mut self, item_toggles: &mut u32) {
        if self.flashlight_on {
            self.flashlight_off(item_toggles);
        } else {
            self.flashlight_on(item_toggles);
        }
    }

    /// A flash this step (a weapon fired): lights a dark room up for the step.
    pub fn flash(&mut self) {
        self.flash = true;
    }

    /// The two colours of the map's particles (snow, rain), from the blended lighting of the flashlight's state.
    pub fn particle_colours(&self) -> [[u8; 3]; 2] {
        self.blended[self.flashlight_on as usize].preset.particle_colours
    }

    /// The flashlight faded in or out by the step `delta_time` (4 a second), held in 0..=4096.
    pub fn fade_flashlight(&mut self, delta_time: i32) {
        let step = ((delta_time as i64 * 16384) >> 12) as i16;
        let fade = if self.flashlight_on { self.flashlight_fade.wrapping_add(step) } else { self.flashlight_fade.wrapping_sub(step) };
        self.flashlight_fade = fade.clamp(0, 4096);
    }

    /// The step's blend: the transition's (by how far the map's value `value` has gone; it ends at its end), else the
    /// chosen lightings as they are; then the current lighting between the flashlight off and on by its fade.
    pub fn blend_step(&mut self, value: i32) {
        match self.transition {
            None => self.blended = self.chosen.clone(),
            Some(t) => {
                let weight = progress(value, t.from, t.to);
                self.blended = [0, 1].map(|i| blend(&self.before[i], &self.chosen[i], weight));
                if weight >= 4096 {
                    self.transition = None;
                }
            }
        }
        self.current = blend(&self.blended[0], &self.blended[1], self.flashlight_fade as i32);
    }

    /// A flash taken: in the dark the step's lighting is the flash preset's; where the flashlight is allowed its
    /// spotlight is 0.3 stronger.
    pub fn take_flash(&mut self, tables: &LightTables) {
        self.flash_lit = false;
        if !self.flash {
            return;
        }
        self.flash = false;
        let flags = self.current.preset.flags;
        if flags & DARK != 0 {
            let flash = usize::try_from(FLASH_PRESET).ok().and_then(|i| tables.presets.get(i)).cloned().unwrap_or_default();
            self.current.set(&flash);
            self.flash_lit = true;
        } else if flags & FLASHLIGHT_ALLOWED != 0 {
            self.current.preset.spotlight = self.current.preset.spotlight.wrapping_add(1228);
        }
    }
}

/// The count of leading sign bits of `x` (leading zeros of a positive value, leading ones of a negative one; 32 for 0
/// and -1): the game's own bit count, which its ranges read.
pub(super) fn sign_bits(x: i32) -> i32 {
    (if x < 0 { !x } else { x }).leading_zeros() as i32
}

/// How far `value` has gone from `from` to `to` (4096ths, 0..=4096; 4096 when they are equal), in as much precision as
/// the range allows: the range's bits past 19 are shifted off it, and the value's past 12 less that.
pub fn progress(value: i32, from: i32, to: i32) -> i32 {
    let value = if from < to {
        value.clamp(from, to)
    } else if to < from {
        value.clamp(to, from)
    } else {
        return 4096;
    };
    let bits = 32i32.wrapping_sub(sign_bits(to.wrapping_sub(from)));
    let shift = if bits.wrapping_add(12) >= 31 { bits.wrapping_sub(19) } else { 0 }.clamp(0, 12);
    value.wrapping_sub(from).wrapping_shl((12 - shift) as u32).wrapping_div(to.wrapping_sub(from).wrapping_shr(shift as u32))
}

/// Two colours mixed: `a` by `rest` and `b` by `weight` (4096ths), each channel's sum shifted down by 12, its low
/// byte.
fn average(a: [u8; 3], b: [u8; 3], rest: i32, weight: i32) -> [u8; 3] {
    std::array::from_fn(|i| ((a[i] as i32).wrapping_mul(rest).wrapping_add((b[i] as i32).wrapping_mul(weight)) >> 12) as u8)
}

/// The lighting `from` blended toward `to` by `weight` (4096ths), each part as it should change: the flags at the half
/// way; the lens flare and the darkness over a half; the fog, the light's kind and the tints with their own timing.
pub fn blend(from: &Lighting, to: &Lighting, weight: i32) -> Lighting {
    let first_half = weight.wrapping_mul(2).clamp(0, 4096);
    let second_half = weight.wrapping_sub(2048).wrapping_mul(2).clamp(0, 4096);
    let (fp, op) = (&from.preset, &to.preset);
    let mut t = Lighting::default();
    t.preset.flags = if weight < 2048 { fp.flags } else { op.flags };
    let rest = 4096i32.wrapping_sub(weight);
    t.preset.particle_colours = [0, 1].map(|i| average(fp.particle_colours[i], op.particle_colours[i], rest, weight));
    t.lens_flare = if from.lens_flare == 0 {
        lerp(0, to.lens_flare as i32, second_half) as i16
    } else {
        lerp(from.lens_flare as i32, to.lens_flare as i32, first_half) as i16
    };
    let darkness_weight = match (fp.flags & DARK != 0, op.flags & DARK != 0) {
        (true, false) => second_half,
        (false, true) => first_half,
        _ => weight,
    };
    t.preset.darkness = lerp(fp.darkness as i32, op.darkness as i32, darkness_weight) as u8;
    if fp.fog_mode == 0 {
        t.preset.fog_mode = op.fog_mode;
        if op.fog_mode != 0 {
            blend_fog(&mut t, from, to, weight, first_half, second_half);
        } else {
            blend_fog(&mut t, from, to, weight, weight, weight);
        }
    } else if op.fog_mode == 0 {
        t.preset.fog_mode = if second_half >= 4096 { op.fog_mode } else { fp.fog_mode };
        blend_fog(&mut t, from, to, weight, second_half, first_half);
    } else {
        t.preset.fog_mode = op.fog_mode;
        blend_fog(&mut t, from, to, weight, weight, weight);
    }
    t.preset.world_tint = std::array::from_fn(|i| lerp(fp.world_tint[i] as i32, op.world_tint[i] as i32, weight) as i16);
    let tp = &mut t.preset;
    match (fp.light_kind, op.light_kind) {
        // A point light to a spotlight: the point light fades out over the first 5/6, the spotlight in over the rest.
        (1, 2) => {
            if weight < 3413 {
                let w = (weight.wrapping_mul(4915) >> 12).clamp(0, 4096);
                tp.light_kind = fp.light_kind;
                tp.spotlight = lerp(fp.spotlight as i32, 0, w) as i16;
            } else {
                let w = weight.wrapping_sub(3413).wrapping_mul(6).clamp(0, 4096);
                tp.light_kind = op.light_kind;
                tp.spotlight = lerp(0, op.spotlight as i32, w) as i16;
            }
        }
        // A spotlight to a point light: the spotlight fades out over the first sixth, the point light in over the rest.
        (2, 1) => {
            if weight < 682 {
                let w = weight.wrapping_mul(6).clamp(0, 4096);
                tp.light_kind = fp.light_kind;
                tp.spotlight = lerp(fp.spotlight as i32, 0, w) as i16;
            } else {
                let w = (weight.wrapping_sub(682).wrapping_mul(4915) >> 12).clamp(0, 4096);
                tp.light_kind = op.light_kind;
                tp.spotlight = lerp(0, op.spotlight as i32, w) as i16;
            }
        }
        (from_kind, to_kind) => {
            tp.light_kind = if from_kind != 0 && to_kind == 0 && weight < 4096 { from_kind } else { to_kind };
            tp.spotlight = lerp(fp.spotlight as i32, op.spotlight as i32, weight) as i16;
        }
    }
    let tint_weight = if fp.tint_overlap == 0 && op.tint_overlap != 0 { second_half } else { weight };
    let tint_rest = 4096i32.wrapping_sub(tint_weight);
    tp.light_tint = average(fp.light_tint, op.light_tint, tint_rest, tint_weight);
    tp.tint = average(fp.tint, op.tint, tint_rest, tint_weight);
    tp.tint_overlap = (tp.light_tint != [0; 3] || tp.tint != [0; 3]) as u8;
    t
}

/// The fog part of a blend: the brightness and the lighting's fog distance by `weight` (the brightness as it is when
/// both are the same), the preset's fog distance by `distance_weight`, the world light by `weight`, the fog's colour
/// by `colour_weight`.
fn blend_fog(t: &mut Lighting, from: &Lighting, to: &Lighting, weight: i32, distance_weight: i32, colour_weight: i32) {
    t.brightness = if from.brightness != to.brightness {
        lerp(from.brightness as i32, to.brightness as i32, weight) as i16
    } else {
        to.brightness
    };
    t.fog_distance = lerp(from.fog_distance, to.fog_distance, weight);
    t.preset.fog_distance = lerp(from.preset.fog_distance, to.preset.fog_distance, distance_weight);
    t.preset.world_light = lerp(from.preset.world_light as i32, to.preset.world_light as i32, weight) as i16;
    t.preset.fog_colour = average(from.preset.fog_colour, to.preset.fog_colour, 4096i32.wrapping_sub(colour_weight), colour_weight);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preset(flags: u8, darkness: u8) -> Preset {
        Preset { flags, darkness, ..Preset::default() }
    }

    fn lighting(preset: Preset) -> Lighting {
        let mut l = Lighting::default();
        l.set(&preset);
        l
    }

    /// The flags pick the brightness and the lens flare; the fog mode the fog distance (2: none; 5: left as it was).
    #[test]
    fn a_presets_lighting() {
        let mut l = Lighting::default();
        l.set(&Preset { flags: BRIGHTNESS_ON | DARK, fog_mode: 1, fog_distance: 40960, ..Preset::default() });
        assert_eq!((l.brightness, l.lens_flare, l.fog_distance), (4096, 0, 40960));
        l.set(&Preset { flags: LENS_FLARE_ON, fog_mode: 5, fog_distance: 7, ..Preset::default() });
        assert_eq!((l.brightness, l.lens_flare, l.fog_distance), (0, 4096, 40960));
        l.set(&Preset { fog_mode: 2, fog_distance: 7, ..Preset::default() });
        assert_eq!(l.fog_distance, 0);
    }

    /// Changing presets: the same one twice is no flashlight; the blended lightings are where a transition starts.
    #[test]
    fn changing_presets() {
        let tables = LightTables { presets: (0..12).map(|i| preset(0, i * 10)).collect(), ..LightTables::default() };
        let mut env = Environment::default();
        env.blended[1].preset.darkness = 77;
        env.change_presets(&tables, 3, 3, None);
        assert_eq!((env.chosen[0].preset.darkness, env.chosen[1].preset.darkness, env.no_flashlight), (30, 30, true));
        assert_eq!(env.before[1].preset.darkness, 77);
        let t = Some(Transition { from: 0, to: 100 });
        env.change_presets(&tables, 4, 5, t);
        assert_eq!((env.chosen[0].preset.darkness, env.chosen[1].preset.darkness, env.no_flashlight), (40, 50, false));
        assert_eq!(env.transition, t);
        // Past the table: a blank preset.
        env.change_presets(&tables, 40, -1, None);
        assert_eq!(env.chosen[0].preset, Preset::default());
    }

    /// The flashlight's switches keep the save's item toggle (bit 2) in step, other bits left.
    #[test]
    fn the_flashlight_and_the_save() {
        let mut env = Environment::default();
        let mut toggles = 0x10;
        env.flashlight_off(&mut toggles);
        assert_eq!((env.flashlight_on, toggles), (false, 0x12));
        env.toggle_flashlight(&mut toggles);
        assert_eq!((env.flashlight_on, toggles), (true, 0x10));
        env.toggle_flashlight(&mut toggles);
        assert_eq!((env.flashlight_on, toggles), (false, 0x12));
        env.flashlight_on(&mut toggles);
        assert_eq!((env.flashlight_on, toggles), (true, 0x10));
    }

    /// The particles' colours come from the blended lighting of the flashlight's state.
    #[test]
    fn particle_colours_by_the_flashlight() {
        let mut env = Environment::default();
        env.blended[0].preset.particle_colours = [[1, 2, 3], [4, 5, 6]];
        env.blended[1].preset.particle_colours = [[7, 8, 9], [10, 11, 12]];
        assert_eq!(env.particle_colours(), [[1, 2, 3], [4, 5, 6]]);
        env.flashlight_on = true;
        assert_eq!(env.particle_colours(), [[7, 8, 9], [10, 11, 12]]);
    }

    /// The flashlight fades 4 a second: a 30th of a second (136) is (136 x 16384) >> 12 = 544, held in 0..=4096.
    #[test]
    fn the_flashlight_fades() {
        let mut env = Environment { flashlight_on: true, ..Environment::default() };
        env.fade_flashlight(136);
        assert_eq!(env.flashlight_fade, 544);
        for _ in 0..8 {
            env.fade_flashlight(136);
        }
        assert_eq!(env.flashlight_fade, 4096);
        env.flashlight_on = false;
        env.fade_flashlight(4096);
        assert_eq!(env.flashlight_fade, 0);
    }

    /// The progress: 4096 when from and to are equal; else in 4096ths, the value held in the range, the range read
    /// either way, a wide range shifted (bits past 19).
    #[test]
    fn progress_by_the_range() {
        assert_eq!(progress(5, 7, 7), 4096);
        assert_eq!(progress(50, 0, 100), 2048);
        assert_eq!(progress(-20, 0, 100), 0);
        assert_eq!(progress(500, 0, 100), 4096);
        // 100 down to 0, at 25: (25 - 100) << 12 / -100 = 3072.
        assert_eq!(progress(25, 100, 0), 3072);
        // 0 to 100 metres (409600, 19 bits): no shift yet; 409600 << 12 / 409600.
        assert_eq!(progress(409_600, 0, 409_600), 4096);
        // 0 to 2^24 (25 bits): shifted by 6, (2^23 << 6) / 2^18.
        assert_eq!(progress(1 << 23, 0, 1 << 24), 2048);
        assert_eq!(progress(3, 0, 1 << 24), 0);
    }

    /// The sign bits as the game counts them.
    #[test]
    fn sign_bits_count() {
        assert_eq!((sign_bits(0), sign_bits(-1), sign_bits(1), sign_bits(8191), sign_bits(-100)), (32, 32, 31, 19, 25));
    }

    /// A blend of two lightings by its parts: the flags at the half way, the darkness over the half by the dark flags,
    /// the colours mixed by their low bytes, the fog distance and world light by the weight.
    #[test]
    fn blending_two_lightings() {
        let mut a = lighting(Preset { flags: DARK, darkness: 100, fog_mode: 1, fog_distance: 4096, ..Preset::default() });
        let mut b = lighting(Preset { flags: FLASHLIGHT_ALLOWED, darkness: 200, fog_mode: 1, fog_distance: 8192, ..Preset::default() });
        a.preset.world_light = 1000;
        b.preset.world_light = 3000;
        a.preset.fog_colour = [100, 0, 255];
        b.preset.fog_colour = [200, 255, 0];
        a.preset.particle_colours = [[10, 20, 30], [0, 0, 0]];
        b.preset.particle_colours = [[30, 40, 50], [255, 255, 255]];
        let t = blend(&a, &b, 1024);
        assert_eq!(t.preset.flags, DARK);
        // Dark to not dark: the darkness over the second half, untouched before it.
        assert_eq!(t.preset.darkness, 100);
        // lerp(4096, 8192, 1024) = 3072 + 2048.
        assert_eq!((t.fog_distance, t.preset.fog_distance, t.preset.world_light), (5120, 5120, 1500));
        // (100 x 3072 + 200 x 1024) >> 12 = 125; (255 x 1024) >> 12 = 63; (255 x 3072) >> 12 = 191.
        assert_eq!(t.preset.fog_colour, [125, 63, 191]);
        assert_eq!(t.preset.particle_colours, [[15, 25, 35], [63, 63, 63]]);
        let t = blend(&a, &b, 3072);
        // Past the half way: the second's flags; the darkness at second_half (2048): 50 + 100.
        assert_eq!((t.preset.flags, t.preset.darkness), (FLASHLIGHT_ALLOWED, 150));
    }

    /// The fog between none and some: fog on at once (its mode the second's) with the distance over the first half;
    /// fog off only at the end, the distance over the second half.
    #[test]
    fn blending_fog_on_and_off() {
        let none = lighting(Preset { fog_mode: 0, fog_distance: 0, fog_colour: [0, 0, 0], ..Preset::default() });
        let fog = lighting(Preset { fog_mode: 1, fog_distance: 40960, fog_colour: [200, 200, 200], ..Preset::default() });
        let t = blend(&none, &fog, 1024);
        // The preset's distance at first_half (2048): 20480; the colour at second_half (0): none yet.
        assert_eq!((t.preset.fog_mode, t.preset.fog_distance, t.preset.fog_colour), (1, 20480, [0, 0, 0]));
        let t = blend(&fog, &none, 1024);
        // Its mode kept until second_half reaches 4096; the distance at second_half (0), the colour at first_half.
        assert_eq!((t.preset.fog_mode, t.preset.fog_distance, t.preset.fog_colour), (1, 40960, [100, 100, 100]));
        assert_eq!(blend(&fog, &none, 4096).preset.fog_mode, 0);
    }

    /// A point light to a spotlight: before 3413 the point light at (w x 4915) >> 12; after, the spotlight at
    /// (w - 3413) x 6. Back: before 682 the spotlight at 6w; after, the point light at ((w - 682) x 4915) >> 12. A light
    /// to none stays until the end.
    #[test]
    fn blending_the_lights_kind() {
        let point = lighting(Preset { light_kind: 1, spotlight: 4096, ..Preset::default() });
        let spot = lighting(Preset { light_kind: 2, spotlight: 2048, ..Preset::default() });
        let t = blend(&point, &spot, 2048);
        // w = 2457: lerp(4096, 0, 2457) = (4096 x 1639) >> 12 = 1639.
        assert_eq!((t.preset.light_kind, t.preset.spotlight), (1, 1639));
        let t = blend(&point, &spot, 3584);
        // w = 171 x 6 = 1026: (2048 x 1026) >> 12 = 513.
        assert_eq!((t.preset.light_kind, t.preset.spotlight), (2, 513));
        let t = blend(&spot, &point, 341);
        // w = 2046: lerp(2048, 0, 2046) = (2048 x 2050) >> 12 = 1025.
        assert_eq!((t.preset.light_kind, t.preset.spotlight), (2, 1025));
        let t = blend(&spot, &point, 2730);
        // w = (2048 x 4915) >> 12 = 2457: (4096 x 2457) >> 12 = 2457.
        assert_eq!((t.preset.light_kind, t.preset.spotlight), (1, 2457));
        let off = lighting(Preset::default());
        assert_eq!(blend(&point, &off, 4095).preset.light_kind, 1);
        assert_eq!(blend(&point, &off, 4096).preset.light_kind, 0);
        assert_eq!(blend(&off, &point, 1).preset.light_kind, 1);
    }

    /// The tints: blended by the weight, or over the second half when the overlap turns on; the overlap on while
    /// either colour is not black.
    #[test]
    fn blending_the_tints() {
        let plain = lighting(Preset::default());
        let tinted = lighting(Preset { tint_overlap: 1, light_tint: [24, 16, 32], tint: [85, 75, 75], ..Preset::default() });
        let t = blend(&plain, &tinted, 2048);
        assert_eq!((t.preset.light_tint, t.preset.tint, t.preset.tint_overlap), ([0; 3], [0; 3], 0));
        let t = blend(&plain, &tinted, 3072);
        // second_half 2048: 12, 8, 16 and 42, 37, 37.
        assert_eq!((t.preset.light_tint, t.preset.tint, t.preset.tint_overlap), ([12, 8, 16], [42, 37, 37], 1));
        let t = blend(&tinted, &plain, 2048);
        assert_eq!((t.preset.light_tint, t.preset.tint_overlap), ([12, 8, 16], 1));
    }

    /// The step's blend: with no transition the chosen lightings, the current one by the flashlight's fade; with one,
    /// from the lightings before by the map's value, ended at its end.
    #[test]
    fn the_steps_blend() {
        let mut env = Environment { chosen: [lighting(preset(0, 40)), lighting(preset(0, 80))], flashlight_fade: 1024, ..Environment::default() };
        env.blend_step(0);
        assert_eq!((env.blended[0].preset.darkness, env.current.preset.darkness), (40, 50));
        env.before = env.blended.clone();
        env.chosen = [lighting(preset(0, 140)), lighting(preset(0, 180))];
        env.transition = Some(Transition { from: 0, to: 100 });
        env.blend_step(50);
        assert_eq!((env.blended[0].preset.darkness, env.blended[1].preset.darkness), (90, 130));
        assert!(env.transition.is_some());
        env.blend_step(120);
        assert_eq!((env.blended[0].preset.darkness, env.transition), (140, None));
    }

    /// A flash: in the dark the flash preset (8); where the flashlight is allowed the spotlight 1228 stronger; once.
    #[test]
    fn a_flash() {
        let tables = LightTables { presets: (0..10).map(|i| preset(0, i)).collect(), ..LightTables::default() };
        let mut env = Environment { current: lighting(preset(DARK, 3)), ..Environment::default() };
        env.flash();
        env.take_flash(&tables);
        assert_eq!((env.current.preset.darkness, env.flash), (8, false));
        env.current = lighting(Preset { flags: FLASHLIGHT_ALLOWED, spotlight: 100, ..Preset::default() });
        env.flash();
        env.take_flash(&tables);
        env.take_flash(&tables);
        assert_eq!(env.current.preset.spotlight, 1328);
    }

    /// The light's two places on Harry.
    #[test]
    fn attachments() {
        let chest = Attachment::on_chest();
        assert_eq!((chest.strength, chest.bone, chest.turn_bone, chest.place, chest.angles), (4096, Some(1), Some(0), [-327, -1146, 491], [-170, 0, 0]));
        let behind = Attachment::for_loading_screen();
        assert_eq!((behind.bone, behind.place, behind.angles), (Some(0), [0, -819, -8192], [113, 0, 0]));
    }
}
