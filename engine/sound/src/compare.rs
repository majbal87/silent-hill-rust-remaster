// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The comparison against Version 1: a recording of Version 1 (the reference) and our render of the same moment,
//! compared by what is heard. Both are put on one clock by the game frame of the request: each recording names the
//! sample where that frame starts (`Anchor`; ours from our timeline, Version 1's from its capture's field list), so a
//! sound that starts late in ours shows late, never lined away. Then: when each sound starts, each moment's level,
//! each moment's spectrum in the ear's bands, and how alike left and right are.
//!
//! The pass marks (`Marks`) are set from what a listener hears, never from a measurement:
//! - A start within 5 ms: listeners hear a sound moved by about 10 ms in a steady beat (the smallest timing change
//!   heard there is a few per cent of the beat, about 10 ms at a game's or a song's pace); half of it.
//! - Each 20 ms window's level within 1 dB: the smallest change in loudness a listener hears is about 1 dB. Counted
//!   where either recording is within 40 dB of the reference's loudest window: quieter moments sit under the loud ones.
//! - Each 20 ms window's third-octave bands (about the ear's own bands): the largest band difference, at the median
//!   window, within 3 dB, where a single band's change starts to be heard as a change of tone. Bands more than 50 dB
//!   under the window's loudest band are not counted (masked).
//! - Left-right likeness within 0.04 of the reference's: the smallest change listeners hear between two very alike
//!   sides.

use crate::fft::{Complex, Fft};
use crate::steps::Timeline;
use crate::wav::Wav;
use engine::mixer::When;

/// The pass marks, from hearing (see the header).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marks {
    pub start_ms: f64,
    pub level_db: f32,
    pub level_range_db: f32,
    pub band_db: f32,
    pub band_range_db: f32,
    pub likeness: f32,
}

impl Default for Marks {
    fn default() -> Marks {
        Marks { start_ms: 5.0, level_db: 1.0, level_range_db: 40.0, band_db: 3.0, band_range_db: 50.0, likeness: 0.04 }
    }
}

/// Where the game frame of the request starts in a recording, in samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Anchor(pub u64);

impl Anchor {
    /// In our render: frame `frame` on our timeline (rendered from frame 0).
    pub fn ours(timeline: &Timeline, frame: u64) -> Anchor {
        Anchor(timeline.sample(frame, When(0)))
    }

    /// In a Version 1 capture (game.wav and fields.txt): game.wav ends with the newest field's samples, and each
    /// field's line counts its samples (the sixth column), so field `field` starts that many samples back from the end.
    pub fn version_1(fields: &str, wav_frames: usize, field: u64) -> Result<Anchor, String> {
        let mut after = 0u64;
        let mut found = false;
        for line in fields.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
            let cols: Vec<&str> = line.split('\t').collect();
            let parse = |n: usize| -> Result<u64, String> {
                cols.get(n).and_then(|c| c.trim().parse().ok()).ok_or_else(|| format!("fields.txt: no number in column {} of {line:?}", n + 1))
            };
            let f = parse(0)?;
            if f >= field {
                after += parse(5)?;
                found |= f == field;
            }
        }
        if !found {
            return Err(format!("fields.txt has no field {field}"));
        }
        (wav_frames as u64).checked_sub(after).map(Anchor).ok_or_else(|| format!("game.wav is shorter than the fields from {field} on"))
    }
}

/// How sound starts are found: a short window louder than `threshold` and `rise` times louder than any of the
/// windows in the `lookback_ms` before it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Onsets {
    pub threshold: f32,
    pub window_ms: f64,
    pub rise: f32,
    pub lookback_ms: f64,
}

impl Default for Onsets {
    /// About 50 dB below full, 2 ms windows, twice as loud (6 dB) as the 10 ms before.
    fn default() -> Onsets {
        Onsets { threshold: 0.003, window_ms: 2.0, rise: 2.0, lookback_ms: 10.0 }
    }
}

impl Onsets {
    /// Where sounds start in `signal`, in samples: each one's first sample over the level around it.
    pub fn find(&self, signal: &[f32], rate: u32) -> Vec<usize> {
        let window = ((f64::from(rate) * self.window_ms / 1000.0).round() as usize).max(1);
        let back = ((self.lookback_ms / self.window_ms).round() as usize).max(1);
        let peaks: Vec<f32> = signal.chunks(window).map(|w| w.iter().fold(0.0f32, |m, v| m.max(v.abs()))).collect();
        let mut found = Vec::new();
        for k in 0..peaks.len() {
            let before = peaks[k.saturating_sub(back)..k].iter().fold(0.0f32, |m, v| m.max(*v));
            if peaks[k] > self.threshold && peaks[k] > self.rise * before {
                // Its first sample over the level around it, from the window before (a start can sit at its end).
                let level = self.threshold.max(self.rise * before);
                let from = k.saturating_sub(1) * window;
                let to = ((k + 1) * window).min(signal.len());
                if let Some(at) = (from..to).find(|&n| signal[n].abs() > level)
                    && found.last().is_none_or(|last| at > *last)
                {
                    found.push(at);
                }
            }
        }
        found
    }
}

/// Sound starts compared on the request's clock.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Times {
    /// Each matched start: the reference's and ours' (each in its own recording), and ours' difference on the
    /// request's clock (samples; later is more).
    pub pairs: Vec<(usize, usize, i64)>,
    /// The reference's starts with none of ours within `reach`, and ours with none of the reference's.
    pub missing: Vec<usize>,
    pub extra: Vec<usize>,
    /// The largest difference among the pairs (samples).
    pub worst: i64,
}

/// Matches the starts within `reach` samples, ours read `shift` samples later than the reference's (our anchor less
/// the reference's), never lined up on the sounds themselves.
pub fn compare_times(reference: &[usize], ours: &[usize], shift: i64, reach: usize) -> Times {
    let mut used = vec![false; ours.len()];
    let mut t = Times::default();
    for &a in reference {
        let best = ours
            .iter()
            .enumerate()
            .filter(|(n, _)| !used[*n])
            .map(|(n, &b)| (n, b, b as i64 - shift - a as i64))
            .filter(|(_, _, d)| d.unsigned_abs() as usize <= reach)
            .min_by_key(|(_, _, d)| d.abs());
        match best {
            Some((n, b, d)) => {
                used[n] = true;
                t.pairs.push((a, b, d));
                t.worst = t.worst.max(d.abs());
            }
            None => t.missing.push(a),
        }
    }
    t.extra = ours.iter().zip(&used).filter(|(_, u)| !**u).map(|(b, _)| *b).collect();
    t
}

/// `ours` on the reference's samples: sample n of the result is ours' sample n + `shift` (silence outside it).
fn on_reference(ours: &[f32], len: usize, shift: i64) -> Vec<f32> {
    (0..len)
        .map(|n| {
            let m = n as i64 + shift;
            if m < 0 { 0.0 } else { ours.get(m as usize).copied().unwrap_or(0.0) }
        })
        .collect()
}

/// The level (root mean square) of each `window_ms` window.
pub fn levels(signal: &[f32], rate: u32, window_ms: f64) -> Vec<f32> {
    let window = ((f64::from(rate) * window_ms / 1000.0).round() as usize).max(1);
    signal.chunks(window).map(|w| (w.iter().map(|v| v * v).sum::<f32>() / w.len() as f32).sqrt()).collect()
}

fn db(v: f32) -> f32 {
    20.0 * v.max(1e-10).log10()
}

/// The largest level difference in dB of the 20 ms windows where either is within `range_db` of the reference's
/// loudest (both on the reference's samples).
pub fn level_difference(reference: &[f32], ours: &[f32], rate: u32, range_db: f32) -> f32 {
    let (a, b) = (levels(reference, rate, 20.0), levels(ours, rate, 20.0));
    let loudest = db(a.iter().fold(0.0f32, |m, v| m.max(*v)));
    let floor = loudest - range_db;
    a.iter()
        .zip(&b)
        .filter(|(x, y)| db(**x) >= floor || db(**y) >= floor)
        .map(|(x, y)| (db(x.max(10f32.powf(floor / 20.0))) - db(y.max(10f32.powf(floor / 20.0)))).abs())
        .fold(0.0, f32::max)
}

/// Each `window_ms` window's spectrum (Hann window, magnitudes, the FFT's size the next power of two), with the
/// FFT's size.
pub fn spectra(signal: &[f32], rate: u32, window_ms: f64) -> (Vec<Vec<f32>>, usize) {
    let window = ((f64::from(rate) * window_ms / 1000.0).round() as usize).max(2);
    let size = window.next_power_of_two();
    let fft = Fft::new(size);
    let hann: Vec<f32> =
        (0..window).map(|n| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * n as f64 / window as f64).cos()) as f32).collect();
    let mut buf = vec![Complex::ZERO; size];
    let all = signal
        .chunks_exact(window)
        .map(|w| {
            buf.fill(Complex::ZERO);
            for ((b, v), h) in buf.iter_mut().zip(w).zip(&hann) {
                b.re = v * h;
            }
            fft.forward(&mut buf);
            buf[..=size / 2].iter().map(|c| c.norm()).collect()
        })
        .collect();
    (all, size)
}

/// The third-octave bands' edges in Hz up to `top`: one band under 224 Hz (a 20 ms window cannot tell the ear's
/// low bands apart), then the bands centred on 250 Hz, 315 Hz ... (each a third of an octave).
fn band_edges(top: f64) -> Vec<f64> {
    let mut edges = vec![0.0];
    let mut centre = 250.0f64;
    while centre * 2f64.powf(1.0 / 6.0) <= top {
        edges.push(centre * 2f64.powf(-1.0 / 6.0));
        centre *= 2f64.powf(1.0 / 3.0);
    }
    edges.push(centre * 2f64.powf(-1.0 / 6.0));
    edges
}

/// Each band's power in dB from a window's spectrum.
fn band_levels(spectrum: &[f32], size: usize, rate: u32, edges: &[f64]) -> Vec<f32> {
    let hz = f64::from(rate) / size as f64;
    edges
        .windows(2)
        .map(|e| {
            let p: f32 = spectrum.iter().enumerate().filter(|(k, _)| (e[0]..e[1]).contains(&(*k as f64 * hz))).map(|(_, m)| m * m).sum();
            10.0 * p.max(1e-20).log10()
        })
        .collect()
}

/// How far apart two recordings' tone is: for each 20 ms window where either sounds, the largest difference in dB
/// of the third-octave bands within `range_db` of the window's loudest band; the median window's.
pub fn band_difference(reference: &[f32], ours: &[f32], rate: u32, range_db: f32) -> f32 {
    let ((a, size), (b, _)) = (spectra(reference, rate, 20.0), spectra(ours, rate, 20.0));
    let edges = band_edges(f64::from(rate) / 2.0);
    let mut d: Vec<f32> = a
        .iter()
        .zip(&b)
        .filter_map(|(x, y)| {
            let (bx, by) = (band_levels(x, size, rate, &edges), band_levels(y, size, rate, &edges));
            let top = bx.iter().chain(&by).fold(f32::MIN, |m, v| m.max(*v));
            if top < -100.0 {
                return None;
            }
            let floor = top - range_db;
            Some(bx.iter().zip(&by).filter(|(p, q)| **p >= floor || **q >= floor).map(|(p, q)| (p.max(floor) - q.max(floor)).abs()).fold(0.0, f32::max))
        })
        .collect();
    if d.is_empty() {
        return 0.0;
    }
    d.sort_by(f32::total_cmp);
    d[d.len() / 2]
}

/// How alike left and right are: 1 the same, 0 nothing in common, -1 one the other upside down.
pub fn left_right_likeness(left: &[f32], right: &[f32]) -> f32 {
    let (mut lr, mut ll, mut rr) = (0.0f64, 0.0f64, 0.0f64);
    for (l, r) in left.iter().zip(right) {
        let (l, r) = (f64::from(*l), f64::from(*r));
        lr += l * r;
        ll += l * l;
        rr += r * r;
    }
    if ll == 0.0 || rr == 0.0 {
        return if ll == rr { 1.0 } else { 0.0 };
    }
    (lr / (ll * rr).sqrt()) as f32
}

/// The whole comparison of two recordings at one rate.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub rate: u32,
    pub times: Times,
    /// The largest level difference of the 20 ms windows, in dB.
    pub levels: f32,
    /// The median window's largest third-octave band difference, in dB.
    pub bands: f32,
    /// Left-right likeness: the reference's, ours'.
    pub likeness: (f32, f32),
}

impl Report {
    /// Every start within the mark, none missing or extra; levels, bands and likeness within theirs.
    pub fn passes(&self, m: &Marks) -> bool {
        let start = (m.start_ms * f64::from(self.rate) / 1000.0).floor() as i64;
        self.times.worst <= start
            && self.times.missing.is_empty()
            && self.times.extra.is_empty()
            && self.levels <= m.level_db
            && self.bands <= m.band_db
            && (self.likeness.0 - self.likeness.1).abs() <= m.likeness
    }
}

/// Compares our render with the reference recording (the same rate; render ours at the reference's rate), each
/// anchored on the request's game frame.
pub fn compare(reference: &Wav, at: Anchor, ours: &Wav, our_at: Anchor, marks: &Marks) -> Result<Report, String> {
    if reference.rate != ours.rate {
        return Err(format!("the reference is at {} and ours at {}: render ours at the reference's rate", reference.rate, ours.rate));
    }
    let rate = reference.rate;
    let shift = our_at.0 as i64 - at.0 as i64;
    let (a, b) = (reference.mono(), ours.mono());
    let onsets = Onsets::default();
    // Starts are matched within 20 ms: a start further off than that is missing and extra, which fails as well.
    let times = compare_times(&onsets.find(&a, rate), &onsets.find(&b, rate), shift, (rate / 50) as usize);
    let side = |w: &Wav, n: usize| if w.channels > 1 { w.channel(n) } else { w.channel(0) };
    let ours_on = on_reference(&b, a.len(), shift);
    Ok(Report {
        rate,
        levels: level_difference(&a, &ours_on, rate, marks.level_range_db),
        bands: band_difference(&a, &ours_on, rate, marks.band_range_db),
        likeness: (
            left_right_likeness(&side(reference, 0), &side(reference, 1)),
            left_right_likeness(&on_reference(&side(ours, 0), a.len(), shift), &on_reference(&side(ours, 1), a.len(), shift)),
        ),
        times,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::within;

    const RATE: u32 = 44_100;

    /// Notes of a tone (`freq`), 50 ms each, starting at `starts` (samples), at `level`.
    fn notes(len: usize, starts: &[usize], freq: f64, level: f32) -> Vec<f32> {
        let mut s = vec![0.0f32; len];
        for &start in starts {
            for n in 0..2205 {
                if start + n < len {
                    let fade = (1.0 - n as f32 / 2205.0) * level;
                    s[start + n] += fade * (2.0 * std::f64::consts::PI * freq * n as f64 / f64::from(RATE)).sin() as f32;
                }
            }
        }
        s
    }

    fn stereo(l: &[f32], r: &[f32]) -> Wav {
        Wav { rate: RATE, channels: 2, samples: l.iter().zip(r).flat_map(|(a, b)| [*a, *b]).collect() }
    }

    /// The same recording compares as the same and passes.
    #[test]
    fn the_same() {
        within(30, || {
            let s = notes(RATE as usize, &[1000, 9000, 20_000], 1000.0, 0.5);
            let r = compare(&stereo(&s, &s), Anchor(0), &stereo(&s, &s), Anchor(0), &Marks::default()).unwrap();
            assert_eq!((r.times.worst, r.times.pairs.len()), (0, 3));
            assert!(r.levels == 0.0 && r.bands == 0.0 && r.likeness == (1.0, 1.0));
            assert!(r.passes(&Marks::default()));
        });
    }

    /// The request's frame puts both on one clock: ours rendered from 441 samples earlier lines up exactly; every
    /// sound 10 ms late in ours shows 10 ms late (it is not lined away) and fails; one note 3 ms late passes.
    #[test]
    fn times_on_the_requests_clock() {
        within(30, || {
            let reference = notes(RATE as usize, &[1000, 9000, 20_000], 1000.0, 0.5);
            let earlier = notes(RATE as usize, &[1441, 9441, 20_441], 1000.0, 0.5);
            let marks = Marks::default();
            let r = compare(&stereo(&reference, &reference), Anchor(0), &stereo(&earlier, &earlier), Anchor(441), &marks).unwrap();
            assert_eq!(r.times.worst, 0);
            assert!(r.passes(&marks));
            let late = notes(RATE as usize, &[1441, 9441, 20_441], 1000.0, 0.5);
            let r = compare(&stereo(&reference, &reference), Anchor(0), &stereo(&late, &late), Anchor(0), &marks).unwrap();
            assert_eq!(r.times.pairs.iter().map(|p| p.2).collect::<Vec<_>>(), [441, 441, 441]);
            assert!(!r.passes(&marks), "10 ms late is heard");
            let one = notes(RATE as usize, &[1000, 9132, 20_000], 1000.0, 0.5);
            let r = compare(&stereo(&reference, &reference), Anchor(0), &stereo(&one, &one), Anchor(0), &marks).unwrap();
            assert_eq!(r.times.worst, 132);
            assert!(r.times.worst <= 220, "3 ms is within the 5 ms mark");
            // A tone starting at its zero is first heard one sample on; a click where it is.
            assert_eq!(Onsets::default().find(&earlier, RATE), [1442, 9442, 20_442]);
            let mut click = vec![0.0f32; 4410];
            click[441] = 0.8;
            assert_eq!(Onsets::default().find(&click, RATE), [441]);
            // A missing note and an extra one.
            let t = compare_times(&[100, 5000], &[100, 9000], 0, 882);
            assert_eq!((t.missing, t.extra), (vec![5000], vec![9000]));
        });
    }

    /// Levels 0.5 dB apart pass; 2 dB apart do not.
    #[test]
    fn levels_in_db() {
        within(30, || {
            let a = notes(RATE as usize / 2, &[1000, 9000], 1000.0, 0.5);
            let b = notes(RATE as usize / 2, &[1000, 9000], 1000.0, 0.5 * 10f32.powf(0.5 / 20.0));
            let c = notes(RATE as usize / 2, &[1000, 9000], 1000.0, 0.5 * 10f32.powf(2.0 / 20.0));
            assert!((level_difference(&a, &b, RATE, 40.0) - 0.5).abs() < 0.01);
            assert!((level_difference(&a, &c, RATE, 40.0) - 2.0).abs() < 0.01);
        });
    }

    /// The same tone at another level has the same bands; an octave up does not; left and right likeness.
    #[test]
    fn bands_and_likeness() {
        within(30, || {
            let a = notes(RATE as usize / 2, &[0, 2205, 4410, 6615], 1000.0, 0.5);
            let b = notes(RATE as usize / 2, &[0, 2205, 4410, 6615], 1000.0, 0.25);
            let c = notes(RATE as usize / 2, &[0, 2205, 4410, 6615], 2000.0, 0.5);
            // Levels apart, but each band the same 6 dB apart: the largest band difference is the level's.
            assert!((band_difference(&a, &b, RATE, 50.0) - 6.02).abs() < 0.05);
            assert!(band_difference(&a, &c, RATE, 50.0) > 20.0);
            assert_eq!(left_right_likeness(&a, &a), 1.0);
            assert!((left_right_likeness(&a, &a.iter().map(|v| -v).collect::<Vec<_>>()) + 1.0).abs() < 1e-6);
            assert!(compare(&stereo(&a, &a), Anchor(0), &Wav { rate: 48_000, channels: 2, samples: vec![] }, Anchor(0), &Marks::default()).is_err());
        });
    }

    /// Version 1's anchor: game.wav ends with the newest field; field 101 starts the samples of 101 and 102 back.
    #[test]
    fn version_1_anchor() {
        within(10, || {
            let fields = "# field\tseconds\tlate\twork\tqueue\tframes\tcuts\n100\t0.05\t0\t1\t30\t735\t0\n101\t0.03\t0\t1\t30\t736\t0\n102\t0.01\t0\t1\t30\t735\t0\n";
            assert_eq!(Anchor::version_1(fields, 10_000, 101), Ok(Anchor(10_000 - 736 - 735)));
            assert!(Anchor::version_1(fields, 10_000, 99).is_err());
            let timeline = Timeline::new(48_000, engine::pace::GAME_FRAME);
            assert_eq!(Anchor::ours(&timeline, 2), Anchor(timeline.sample(2, When(0))));
        });
    }
}
