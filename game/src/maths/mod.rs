// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The game's maths on plain values, each with the original's rounding. Konami's core (U0): sine and cosine from the
//! sine table (4096 a turn), `atan2`, `rotate_z`, the rotations from three angles in their orders, fixed point, the
//! random numbers. The rest (U6): the angle of a direction, the square root, the matrix product, plane geometry.
//! The 3D scene's (decision MATHS3D): compose, world to view, the view matrix, the rotation of a vector, a
//! point's place on screen, its held depth.

mod angle;
mod core;
mod geometry;
mod hex;
mod matrix;
mod motion;
mod project;
mod vector;

use crate::GameData;

pub use angle::{arc_cos, clamp_arc, shortest_turn, wrap, wrap_signed};
pub use geometry::{circle_meets_segment, crossing, distance_to_segment, segments_cross};
pub use hex::parse_i8;
pub use matrix::{PICTURE_ASPECT, Transform, compose, place, rotate, to_angles_yxz, view_matrix, world_to_view};
pub use project::{depth, screen_place};
pub use motion::{Steer, approach_speed, approach_turn_speed, brake_sideways, clamped_speed_to, limit_along, steer_xz};
pub use vector::{
    camera_distance_sq_xz, distance, distance_xz, farther_xz, from_angles, length, normalize, outer_product,
    rotation_between, sqrt12, to_angles,
};

pub type Matrix = [[i32; 3]; 3];
pub type Vector = [i32; 3];

/// The order a rotation from three angles turns in: the game's three. X then Y then Z; Z then X then Y; and the
/// Z-X-Y rotation turned back (its angles negated, in the reverse order).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Order {
    Xyz,
    Zxy,
    ZxyInverse,
}

/// The random numbers' seed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Random {
    pub seed: u32,
}

// The comparison build (feature `compare`) notes where each number is drawn (`clock::note_draw`); it only reads.
impl Random {
    #[cfg_attr(feature = "compare", track_caller)]
    pub fn next(&mut self) -> u32 {
        #[cfg(feature = "compare")]
        crate::clock::note_draw(std::panic::Location::caller());
        core::random_next(self)
    }

    /// A value in 0..32768: the top 15 bits of the next value.
    #[cfg_attr(feature = "compare", track_caller)]
    pub fn next_15_bits(&mut self) -> i32 {
        #[cfg(feature = "compare")]
        crate::clock::note_draw(std::panic::Location::caller());
        core::random_15_bits(self)
    }

    /// A fraction in 0..1.0 (4.12, 0..4096): 12 bits of the next 15-bit value, each mixed with its neighbour.
    #[cfg_attr(feature = "compare", track_caller)]
    pub fn next_fraction(&mut self) -> i32 {
        #[cfg(feature = "compare")]
        crate::clock::note_draw(std::panic::Location::caller());
        core::random_fraction(self)
    }
}

pub fn sin(data: &GameData, angle: i32) -> i32 {
    core::sin(data, angle)
}

pub fn cos(data: &GameData, angle: i32) -> i32 {
    core::cos(data, angle)
}

pub fn atan2(y: i32, x: i32) -> i32 {
    core::atan2(y, x)
}

pub fn rotate_z(data: &GameData, m: &Matrix, angle: i32) -> Matrix {
    core::rotate_z(data, m, angle)
}

pub fn rotation(data: &GameData, angles: Vector, order: Order) -> Matrix {
    core::rotation(data, angles, order)
}

pub fn mul_fixed(a: i32, b: i32) -> i32 {
    core::mul_fixed(a, b)
}

pub fn lerp(a: i32, b: i32, t: i32) -> i32 {
    core::lerp(a, b, t)
}

pub fn toward_zero(value: i32, by: i32) -> i32 {
    core::toward_zero(value, by)
}

/// The angle of the direction (x, y) (U6).
pub fn angle_of(x: i32, y: i32) -> i32 {
    angle::angle_of(x, y)
}

/// The square root (U6).
pub fn sqrt(value: u32) -> u32 {
    vector::sqrt(value)
}

/// The matrix product (U6).
pub fn mul(a: &Matrix, b: &Matrix) -> Matrix {
    matrix::mul(a, b)
}
