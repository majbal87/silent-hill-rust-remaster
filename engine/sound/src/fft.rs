// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! A plain radix-2 FFT: the reverb's convolution and the comparison tool's spectra. Sizes are powers of two.

use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Complex {
    pub re: f32,
    pub im: f32,
}

impl Complex {
    pub const ZERO: Complex = Complex { re: 0.0, im: 0.0 };

    pub fn new(re: f32, im: f32) -> Complex {
        Complex { re, im }
    }

    pub fn conj(self) -> Complex {
        Complex { re: self.re, im: -self.im }
    }

    pub fn norm(self) -> f32 {
        self.re.hypot(self.im)
    }
}

impl Add for Complex {
    type Output = Complex;
    fn add(self, o: Complex) -> Complex {
        Complex { re: self.re + o.re, im: self.im + o.im }
    }
}

impl Sub for Complex {
    type Output = Complex;
    fn sub(self, o: Complex) -> Complex {
        Complex { re: self.re - o.re, im: self.im - o.im }
    }
}

impl Mul for Complex {
    type Output = Complex;
    fn mul(self, o: Complex) -> Complex {
        Complex { re: self.re * o.re - self.im * o.im, im: self.re * o.im + self.im * o.re }
    }
}

/// An FFT of one size, its twiddles and order made once.
#[derive(Clone, Debug)]
pub struct Fft {
    n: usize,
    /// e^(-2 pi i k / n) for k below n / 2, worked out in f64.
    twiddles: Vec<Complex>,
    reversed: Vec<u32>,
}

impl Fft {
    pub fn new(n: usize) -> Fft {
        assert!(n.is_power_of_two() && n >= 2, "an FFT of {n}");
        let bits = n.trailing_zeros();
        let twiddles = (0..n / 2)
            .map(|k| {
                let a = -2.0 * std::f64::consts::PI * k as f64 / n as f64;
                Complex::new(a.cos() as f32, a.sin() as f32)
            })
            .collect();
        let reversed = (0..n as u32).map(|i| i.reverse_bits() >> (32 - bits)).collect();
        Fft { n, twiddles, reversed }
    }

    /// In place, unscaled.
    pub fn forward(&self, data: &mut [Complex]) {
        self.run(data, false);
    }

    /// In place, scaled by 1 / n, so `inverse(forward(x)) == x`.
    pub fn inverse(&self, data: &mut [Complex]) {
        self.run(data, true);
        let scale = 1.0 / self.n as f32;
        for d in data.iter_mut() {
            d.re *= scale;
            d.im *= scale;
        }
    }

    fn run(&self, d: &mut [Complex], inverse: bool) {
        assert_eq!(d.len(), self.n);
        for (i, &j) in self.reversed.iter().enumerate() {
            if i < j as usize {
                d.swap(i, j as usize);
            }
        }
        let mut len = 2;
        while len <= self.n {
            let half = len / 2;
            let stride = self.n / len;
            for start in (0..self.n).step_by(len) {
                for k in 0..half {
                    let mut w = self.twiddles[k * stride];
                    if inverse {
                        w = w.conj();
                    }
                    let a = d[start + k];
                    let b = d[start + k + half] * w;
                    d[start + k] = a + b;
                    d[start + k + half] = a - b;
                }
            }
            len *= 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::within;

    /// Against the plain sum, and back again.
    #[test]
    fn against_the_plain_sum() {
        within(10, || {
            let n = 64;
            let x: Vec<Complex> = (0..n).map(|i| Complex::new((i as f32 * 0.37).sin(), (i as f32 * 0.11).cos())).collect();
            let mut y = x.clone();
            let fft = Fft::new(n);
            fft.forward(&mut y);
            for (k, yk) in y.iter().enumerate() {
                let mut want = (0.0f64, 0.0f64);
                for (j, xj) in x.iter().enumerate() {
                    let a = -2.0 * std::f64::consts::PI * (j * k) as f64 / n as f64;
                    want.0 += f64::from(xj.re) * a.cos() - f64::from(xj.im) * a.sin();
                    want.1 += f64::from(xj.re) * a.sin() + f64::from(xj.im) * a.cos();
                }
                assert!((f64::from(yk.re) - want.0).abs() < 1e-4 && (f64::from(yk.im) - want.1).abs() < 1e-4, "bin {k}");
            }
            fft.inverse(&mut y);
            for (a, b) in x.iter().zip(&y) {
                assert!((a.re - b.re).abs() < 1e-5 && (a.im - b.im).abs() < 1e-5);
            }
        });
    }
}
