// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The fog's values (gfx/env.rs's fog in V1 and V2): on or off, its near and far distances (256ths of a metre), its
//! ramp (how much fog at each depth step, 0-255, made from the game's 17-point curve over the near distance), its
//! colour and how much it hides at the lighting's fog distance. The rules read `on`, `near` and `far`; the colour
//! helpers (`at`, `colours`, `toward`) are the game's own colour maths, whose results the hand-over carries.

/// The ramp's steps.
pub const RAMP_STEPS: usize = 128;

/// The fog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fog {
    pub on: bool,
    /// Its near and far distances, 256ths of a metre.
    pub near: i32,
    pub far: i32,
    /// How far a depth (256ths of a metre) is shifted down to its ramp step: depths from 1 << shift are all fog.
    pub shift: i32,
    /// How much the fog hides at the lighting's fog distance (4096ths).
    pub intensity: i32,
    pub colour: [u8; 3],
    pub ramp: [u8; RAMP_STEPS],
}

impl Default for Fog {
    fn default() -> Fog {
        Fog { on: false, near: 0, far: 0, shift: 0, intensity: 0, colour: [0; 3], ramp: [0; RAMP_STEPS] }
    }
}

impl Fog {
    /// The distances `near` and `far` (4096ths of a metre) and the ramp: the curve `curve` over the near distance (its
    /// first 256ths in two halves, the second half from 0 toward the first point), then all fog. A near distance under
    /// 1/256 m keeps only the ramp's first step, which is all such a fog ever reads (the original divides by zero
    /// there and walks off the curve into steps nothing reads).
    pub fn set_distance(&mut self, near: i32, far: i32, curve: &[i32; 17]) {
        let near = near >> 4;
        self.near = near;
        self.far = far >> 4;
        self.shift = 32i32.wrapping_sub(super::presets::sign_bits(near.wrapping_sub(1)));
        let point = |j: i32| curve[j as usize];
        let mut i = 0;
        if near <= 0 {
            self.ramp[0] = point(0).clamp(0, 255) as u8;
            i = 1;
        } else {
            let step = 16i32.wrapping_shl(self.shift.wrapping_add(1) as u32).wrapping_div(near);
            let mut t = 0i32;
            while t < 4096 && i < RAMP_STEPS {
                let whole = t >> 8;
                let (span, part, from, to) = if whole == 0 {
                    if t & 0x80 != 0 { (0x80, t & 0x7F, 0, point(0)) } else { (0x80, t & 0x7F, point(0), point(1)) }
                } else {
                    (0x100, t & 0xFF, point(whole), point(whole + 1))
                };
                let v = from.wrapping_mul(span - part).wrapping_add(to.wrapping_mul(part)) / span;
                self.ramp[i] = v.clamp(0, 255) as u8;
                t = t.wrapping_add(step);
                i += 1;
            }
        }
        for r in &mut self.ramp[i..] {
            *r = 255;
        }
    }

    /// The fog at depth `depth` (4096ths of a metre): its ramp step, all fog (255) from 1 << shift on. A depth before
    /// the eye reads the first step.
    pub fn at(&self, depth: i32) -> u8 {
        let d = (depth >> 4).max(0);
        if d >= 1i32.wrapping_shl(self.shift as u32) {
            return 255;
        }
        self.ramp[step_of(d, self.shift)]
    }

    /// The fog at the fog distance `distance` (4096ths of a metre), 0..=4096: the ramp read between its steps; none
    /// before the ramp, all past it. (A ramp too short for a step of its own, under 1/4 m: none.)
    pub fn amount(&self, distance: i32) -> i32 {
        let span = 1i32.wrapping_shl(self.shift as u32);
        let per_step = if span < 0 { span.wrapping_add(0x7F) >> 7 } else { span >> 7 };
        if per_step == 0 {
            return 0;
        }
        let d = distance >> 4;
        let step = d.wrapping_div(per_step);
        let rest = d.wrapping_rem(per_step);
        if step < 0 {
            return 0;
        }
        if step >= RAMP_STEPS as i32 {
            return 4096;
        }
        let here = self.ramp[step as usize] as i32 * 16;
        let next = if step == RAMP_STEPS as i32 - 1 { 4096 } else { self.ramp[step as usize + 1] as i32 * 16 };
        here.wrapping_add(next.wrapping_sub(here).wrapping_mul(rest).wrapping_div(per_step))
    }

    /// How much the fog hides at the lighting's fog distance `distance`: all less the fog there.
    pub fn set_intensity(&mut self, distance: i32) {
        self.intensity = 4096i32.wrapping_sub(self.amount(distance));
    }

    /// The colours of something at depth `depth` (4096ths of a metre) and shade `shade`: (fogged, lit). `fogged` the
    /// fog's colour by as much as the fog covers there (with its intensity); `lit` the tint `tint` at the shade, faded
    /// to black by the fog there. Each channel held to a byte.
    pub fn colours(&self, shade: u8, depth: i32, tint: [u8; 3]) -> ([u8; 3], [u8; 3]) {
        let d = (depth >> 4).max(0);
        let fog = if d < 1i32.wrapping_shl(self.shift as u32) { (self.ramp[step_of(d, self.shift)] as i32) << 4 } else { 0xFF0 };
        let clear = 4096i32.wrapping_sub(self.intensity.wrapping_add(fog)).max(0);
        let fogged = toward(self.colour, [0; 3], clear);
        let light = (shade as i64) << 5;
        let lit = std::array::from_fn(|i| fade(((tint[i] as i64) * light) << 4, 0, fog));
        (fogged, lit)
    }
}

/// The ramp step of depth `d` (256ths of a metre, 0 <= d < 1 << shift).
fn step_of(d: i32, shift: i32) -> usize {
    (d.wrapping_shl(7).wrapping_shr(shift as u32)).clamp(0, RAMP_STEPS as i32 - 1) as usize
}

/// The colour `colour` moved toward `to` by `weight` (4096ths: 0 as it is, 4096 all the way), each channel held to a
/// byte.
pub fn toward(colour: [u8; 3], to: [u8; 3], weight: i32) -> [u8; 3] {
    std::array::from_fn(|i| fade((colour[i] as i64) << 16, to[i], weight))
}

/// The game's colour fade, as its 3D maths chip rounds it: a colour `start` held as 16ths of a channel times 4096,
/// moved toward the channel `to` by `weight` (4096ths): the difference taken in 16ths (shifted down by 12, toward minus
/// infinity), times the weight, added back, shifted down by 12 and by 4, held to 0..=255.
fn fade(start: i64, to: u8, weight: i32) -> u8 {
    let difference = (((to as i64) << 16) - start) >> 12;
    let moved = (difference * weight as i64 + start) >> 12;
    (moved >> 4).clamp(0, 255) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fog's curve as the player's disc holds it (convert/src/tables3d.rs's test).
    const CURVE: [i32; 17] = [0, 0, 38, 76, 94, 112, 133, 153, 176, 189, 209, 220, 230, 240, 245, 250, 255];

    /// 32 to 34 metres (a session's start): near 8192, far 8704, shift 13 (8191 has 19 sign bits), a step of
    /// (16 << 14) / 8192 = 32 along the curve, so every step is on it: steps 0-8 the first points (0), step 12 half way
    /// to 38 (19), step 16 the third point (38), step 64 the ninth (176), step 127 (250 x 32 + 255 x 224) / 256 = 254.
    #[test]
    fn the_ramp_from_the_curve() {
        let mut f = Fog::default();
        f.set_distance(32 * 4096, 34 * 4096, &CURVE);
        assert_eq!((f.near, f.far, f.shift), (8192, 8704, 13));
        assert_eq!(&f.ramp[..9], &[0; 9]);
        assert_eq!((f.ramp[12], f.ramp[16], f.ramp[24], f.ramp[64], f.ramp[127]), (19, 38, 76, 176, 254));
        // 5 metres: near 1280, shift 11, a step of 65536 / 1280 = 51: step 5 (t 255) in the first point's second
        // half (0), step 6 (t 306) 50/256 of the way to 38 (7), step 80 (t 4080) 254; the curve ends there, the rest
        // all fog.
        f.set_distance(5 * 4096, 6 * 4096, &CURVE);
        assert_eq!((f.near, f.shift), (1280, 11));
        assert_eq!((f.ramp[5], f.ramp[6], f.ramp[80], f.ramp[81], f.ramp[127]), (0, 7, 254, 255, 255));
        // No distance: only the first step, the curve's first point.
        f.set_distance(0, 4096, &CURVE);
        assert_eq!((f.near, f.shift, f.ramp[0], f.ramp[1]), (0, 0, 0, 255));
    }

    /// The fog at a depth: its step, all fog from the near distance on.
    #[test]
    fn fog_at_a_depth() {
        let mut f = Fog::default();
        f.set_distance(32 * 4096, 34 * 4096, &CURVE);
        assert_eq!(f.at(16 * 4096), 176);
        assert_eq!(f.at(32 * 4096), 255);
        assert_eq!(f.at(0), 0);
        assert_eq!(f.at(-4096), 0);
    }

    /// The fog at a distance, read between the steps: 16 m (step 64) 176 x 16; 512/4096 m on (32 of a step of 64)
    /// half way to step 65 (177): 2816 + 8; none before the ramp, all past it.
    #[test]
    fn fog_amount_between_steps() {
        let mut f = Fog::default();
        f.set_distance(32 * 4096, 34 * 4096, &CURVE);
        assert_eq!(f.amount(16 * 4096), 2816);
        assert_eq!(f.amount(16 * 4096 + 512), 2824);
        assert_eq!(f.amount(-64 * 16), 0);
        assert_eq!(f.amount(40 * 4096), 4096);
        f.set_intensity(16 * 4096);
        assert_eq!(f.intensity, 4096 - 2816);
    }

    /// A colour toward another: as it is at 0, all the way at 4096, half way at 2048 (rounded down).
    #[test]
    fn colours_toward() {
        assert_eq!(toward([200, 100, 41], [0; 3], 0), [200, 100, 41]);
        assert_eq!(toward([200, 100, 41], [0; 3], 4096), [0; 3]);
        assert_eq!(toward([200, 100, 41], [0; 3], 2048), [100, 50, 20]);
        assert_eq!(toward([0; 3], [255; 3], 2048), [127; 3]);
    }

    /// The colours at depth 512/256 m with a ramp of its step (64), shift 10: fog 1024. Fogged: the fog's colour moved
    /// toward black by 4096 - 1024 (a quarter left). Lit: the tint 128 at shade 255 (8160) is 16711680, its difference
    /// to black -4080, (-4080 x 1024 + 16711680) >> 12 = 3060, >> 4 = 191. A bright tint at full shade is held at 255.
    #[test]
    fn colours_at_a_depth() {
        let f = Fog { colour: [200, 100, 40], shift: 10, ramp: std::array::from_fn(|i| i as u8), ..Fog::default() };
        let (fogged, lit) = f.colours(0xFF, 512 * 16, [128; 3]);
        assert_eq!((fogged, lit), ([50, 25, 10], [191; 3]));
        let (_, lit) = f.colours(0xFF, 0, [200; 3]);
        assert_eq!(lit, [255; 3]);
        // Past the near distance: all fog (0xFF0); with the intensity the fog's colour shows whole.
        let f = Fog { intensity: 16, ..f };
        let (fogged, lit) = f.colours(0xFF, 4096 * 16, [128; 3]);
        assert_eq!((fogged, lit[0]), ([200, 100, 40], 0));
    }
}
