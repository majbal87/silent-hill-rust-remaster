// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The sound held with the game. The game's steps come on the screen's clock and the sound plays on the device's, so
//! a late picture is never heard: the sound plays on through it. But while the Mac does not show the game's window
//! (hidden, minimised, on another Space, wholly covered, the screen asleep) the screen's clock stops calling and the
//! game stands still. Then the sound stands still with it, every voice, every stream and the reverb where they are,
//! and goes on from there with the game's next step. Version 1's rule (its game and its sound run on one clock and
//! cannot part), kept for the one case where ours could: before, the sound played on alone, loops and held notes for
//! as long as the game was away, a spoken line or a movie's sound ahead of its picture from then on.
//!
//! The rule, once:
//! - **Standing still** needs both: the Mac says the window is off the screen, and no step has come for `GUARD_FRAMES`
//!   game frames. Then the sound fades to silence and the renderer stops where it is. A window on the screen never
//!   holds, however late a step is; neither does a window the Mac calls off the screen for a moment while the game
//!   runs on.
//! - **Going on** at the game's next step with the window on the screen, with a fade in. A step while the Mac still
//!   calls the window off the screen keeps the sound still: leaving the game in full screen, the screen's clock calls
//!   a few more times after a gap as the game slides away (work/window-proof's four runs: a gap of 0.57 to 0.64 s, past
//!   the guard, then six calls), and coming back it calls before the Mac says the window is shown (0.17 to 0.25 s).
//!   One hold, from the guard until the game is on the screen again; before, those calls brought the sound back for
//!   half a second between two holds. The steps that come meanwhile are the game catching up with what the sound
//!   played alone: once it has, the sound goes on with it, wherever the window is said to be (held longer, it would
//!   stay behind the game from then on). The streams (spoken lines, a movie's sound) first go back by what the sound
//!   played alone more than the game stepped, so they are where the game is: the line's last half second or so is
//!   heard again, its picture with it.
//!
//! Fixed numbers, ours:
//! - The guard, 30 game frames (half a second) without a step. Measured on this Mac (work/smooth-test's 101 runs, the
//!   window's state and the screen's clock in each): the Mac calls a window off the screen for moments while the game
//!   is seen and runs (switching apps beside it, a Space sliding: 0.05 to 0.4 s, the screen's clock late by up to
//!   0.28 s in them); half a second without a step is past every one of those, so none is ever heard. When the game
//!   is really away the clock stops for as long as it is (1.8 to 37 s in those runs).
//! - The fade to silence and back, 10 ms (no click).

use std::time::Duration;

use crate::render::Renderer;

/// Game frames without a step, the window off the screen, before the sound stands still.
pub const GUARD_FRAMES: u32 = 30;
/// The fade to silence and back.
pub const FADE: Duration = Duration::from_millis(10);

/// What the device does with one block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Block {
    /// Played as it is (the usual run: nothing of the hold touches the sound).
    Play,
    /// Played at a level moving from `from` by `by` each output sample (kept within 0 ..= 1): the fade.
    Fade { from: f32, by: f32 },
    /// Standing still: silence, nothing played, the renderer where it was.
    Still,
}

/// The sound's hold, block by block.
#[derive(Clone, Debug)]
pub struct Hold {
    /// Output samples without a step before the sound stands still; a game frame in output samples; the level's
    /// change each output sample in a fade.
    guard: u64,
    frame: f64,
    fade: f32,
    /// Output samples played since the last step came.
    since: u64,
    still: bool,
    /// The level now: 1 heard, 0 silent, between in a fade.
    level: f32,
    /// Output samples played since a step was last overdue (two game frames without one): the game in step that long.
    steady: u64,
    /// Output samples the sound has played more than the game has stepped, counted while the window is off the
    /// screen and forgotten once the game has been in step for the guard's time.
    alone: f64,
    /// Output samples the streams go back by before the next block is played (going on after standing still).
    back: Option<u64>,
}

impl Hold {
    /// For a device at output rate `rate` whose game frames last `frame` each.
    pub fn new(rate: u32, frame: Duration) -> Hold {
        let frame = frame.as_secs_f64() * f64::from(rate);
        let guard = (frame * f64::from(GUARD_FRAMES)).ceil() as u64;
        let fade = (1.0 / (FADE.as_secs_f64() * f64::from(rate))) as f32;
        Hold { guard, frame, fade, since: 0, steady: 0, still: false, level: 1.0, alone: 0.0, back: None }
    }

    /// The next block of `frames` output samples: `off_screen`, the Mac does not show the game's window now;
    /// `steps`, the game's steps that came since the last block.
    pub fn block(&mut self, off_screen: bool, steps: u32, frames: usize) -> Block {
        if steps > 0 {
            self.since = 0;
        }
        self.steady = if self.since as f64 >= 2.0 * self.frame { 0 } else { self.steady.saturating_add(frames as u64) };
        let was = self.still;
        // What the sound plays more than the game steps, counted while the window is off the screen; a game in step
        // for the guard's time has nothing to make up (it runs, called off the screen or not).
        let counted = (off_screen || was) && self.steady < self.guard;
        if counted {
            self.alone -= f64::from(steps) * self.frame;
        } else {
            self.alone = 0.0;
        }
        // Standing still from the guard on, until a step comes with the window on the screen, or the game has caught up
        // with what the sound played alone (held longer, the sound would stay behind the game: it goes on in step).
        self.still = if was { steps == 0 || (off_screen && self.alone > 0.0) } else { off_screen && self.since >= self.guard };
        self.since = self.since.saturating_add(frames as u64);
        if was && !self.still && counted {
            self.back = Some(self.alone.max(0.0).round() as u64);
            self.alone = 0.0;
        }
        let to = if self.still { 0.0 } else { 1.0 };
        let block = if self.level == to {
            if self.still { Block::Still } else { Block::Play }
        } else {
            let (from, by) = (self.level, if self.still { -self.fade } else { self.fade });
            self.level = (from + by * frames as f32).clamp(0.0, 1.0);
            Block::Fade { from, by }
        };
        if counted && block != Block::Still {
            self.alone += frames as f64;
        }
        block
    }

    /// Going on after standing still: the output samples the streams go back by first (taken once).
    pub fn take_back(&mut self) -> Option<u64> {
        self.back.take()
    }
}

/// One block of the device's: `out` (left, right, ...) played by `renderer`, at the hold's level; silence, the
/// renderer where it was, while the sound stands still. What was done with it.
pub fn play(hold: &mut Hold, renderer: &mut Renderer, off_screen: bool, steps: u32, out: &mut [f32]) -> Block {
    let block = hold.block(off_screen, steps, out.len() / 2);
    if let Some(samples) = hold.take_back() {
        renderer.streams_back(samples);
    }
    match block {
        Block::Play => renderer.render(out, None),
        Block::Still => out.fill(0.0),
        Block::Fade { from, by } => {
            renderer.render(out, None);
            for (k, frame) in out.chunks_exact_mut(2).enumerate() {
                let level = (from + by * k as f32).clamp(0.0, 1.0);
                frame[0] *= level;
                frame[1] *= level;
            }
        }
    }
    block
}

#[cfg(test)]
mod tests {
    use engine::mixer::{Curve, Envelope, Mixer, Pcm, Segment, StreamPcm, VoiceSpec, When};
    use engine::pace::GAME_FRAME;

    use super::*;
    use crate::steps::{Prepare, Timeline};
    use crate::tests::within;

    const RATE: u32 = 48_000;
    /// The spoken line's level rises by this much of full scale each second of it (`run`).
    const LINE_A_SECOND: f64 = 0.25 / 30.0;

    fn held_note() -> Envelope {
        let at_once = Segment { curve: Curve::Linear, rising: true, time: 0.0, to_level: 1.0, floor: 0.0 };
        let sustain = Segment { curve: Curve::Linear, rising: false, time: f32::INFINITY, to_level: 0.0, floor: 0.0 };
        let release = Segment { curve: Curve::Linear, rising: false, time: 0.0, to_level: 0.0, floor: 0.0 };
        Envelope { attack: at_once, decay: at_once, sustain, release }
    }

    fn inside(spans: &[(f64, f64)], t: f64) -> bool {
        spans.iter().any(|&(a, b)| (a..b).contains(&t))
    }

    /// The device's thread as it runs (device.rs `on_block`), offline: blocks of `block` output samples one after
    /// another on the device's own clock, each taking the steps that came before it. The game: a looping note on
    /// the left (a held note, a room's hum) and a spoken line on the right (a stream whose level rises steadily, so the
    /// level heard says where in the line the sound is), both started at the first step; a step each game frame,
    /// except in `stops` (seconds), when none comes and the game's clock starts again after; the window off the screen
    /// in `offs`. Without `with_hold` every block is played whatever comes (the device before the hold). The sound,
    /// and the game's time by its steps at the end (seconds).
    fn run(block: usize, seconds: f64, stops: &[(f64, f64)], offs: &[(f64, f64)], with_hold: bool) -> (Vec<f32>, f64) {
        let mixer = Mixer::new(GAME_FRAME);
        let tone: Vec<i16> = (0..480).map(|n| (8_192.0 * (std::f64::consts::TAU * f64::from(n) / 48.0).sin()).round() as i16).collect();
        let note = mixer.samples().add(Pcm { samples: tone, rate: RATE, loop_start: Some(0) });
        let line: Vec<i16> = (0..30 * RATE as usize).map(|n| (n as f64 * 8_192.0 / (30.0 * f64::from(RATE))).round() as i16).collect();
        let line = mixer.streams().add(StreamPcm { samples: line, rate: RATE, stereo: false });
        let mut prepare = Prepare::new(Timeline::new(RATE, GAME_FRAME));
        let mut renderer = Renderer::new(RATE);
        let mut hold = Hold::new(RATE, GAME_FRAME);
        let frame = GAME_FRAME.as_secs_f64();
        let (mut out, mut steps, mut next_step) = (Vec::new(), 0u64, 0.0f64);
        let mut buffer = vec![0.0f32; 2 * block];
        while (out.len() / 2) as f64 / f64::from(RATE) < seconds {
            let now = (out.len() / 2) as f64 / f64::from(RATE);
            let mut came = 0u32;
            if inside(stops, now) {
                next_step = now;
            }
            while next_step <= now && !inside(stops, now) {
                if steps == 0 {
                    mixer.play(VoiceSpec { sample: note, loop_start: Some(0), rate: 1.0, left: 1.0, right: 0.0, envelope: held_note(), reverb: false }, When(0));
                    mixer.start_stream(line, 0, 0.0, 1.0, When(0));
                }
                renderer.push(prepare.step(mixer.end_step(), mixer.samples(), mixer.streams()));
                (steps, next_step, came) = (steps + 1, next_step + frame, came + 1);
            }
            if with_hold {
                play(&mut hold, &mut renderer, inside(offs, now), came, &mut buffer);
            } else {
                renderer.render(&mut buffer, None);
            }
            out.extend_from_slice(&buffer);
        }
        (out, steps as f64 * frame)
    }

    fn at(seconds: f64) -> usize {
        2 * (seconds * f64::from(RATE)) as usize
    }

    fn loudest(sound: &[f32]) -> f32 {
        sound.iter().fold(0.0, |a, v| a.max(v.abs()))
    }

    /// The guard, the fade and two blocks, in seconds: the most the sound plays on after the game's last step.
    fn guard_and_blocks(block: usize) -> f64 {
        f64::from(GUARD_FRAMES) * GAME_FRAME.as_secs_f64() + FADE.as_secs_f64() + 2.0 * block as f64 / f64::from(RATE)
    }

    /// How far the spoken line stands from the game at `sound`'s end, in seconds (the line's place from its level
    /// there; in step, the sound is up to a game frame and a block past the game's last step).
    fn line_ahead(sound: &[f32], game: f64) -> f64 {
        f64::from(sound[sound.len() - 1]) / LINE_A_SECOND - game
    }

    fn in_step(block: usize) -> f64 {
        3.0 * GAME_FRAME.as_secs_f64() + 2.0 * block as f64 / f64::from(RATE)
    }

    /// The finding: the player leaves the game's screen for 10 s while a note holds and a line is spoken. The game
    /// stands still that long; so must its sound, and the line must go on where the game is, not 10 s further.
    #[test]
    fn the_sound_holds_while_the_game_is_off_the_screen() {
        within(120, || {
            // The window off the screen at 2 s, its last step then; back 10 s later (3 s with the other block sizes);
            // 2 s more.
            for (block, back) in [(512usize, 12.0), (64, 5.0), (4096, 5.0)] {
                let (sound, game) = run(block, back + 2.0, &[(2.0, back)], &[(2.0, back)], true);
                assert!(loudest(&sound[at(1.5)..at(2.0)]) > 0.2, "block {block}: the note sounds before");
                let away = loudest(&sound[at(2.0 + guard_and_blocks(block))..at(back)]);
                assert_eq!(away, 0.0, "block {block}: the sound plays on alone while the game stands still (loudest {away})");
                assert!(loudest(&sound[at(back + 0.5)..at(back + 1.0)]) > 0.2, "block {block}: the note sounds again");
                let ahead = line_ahead(&sound, game);
                assert!(ahead.abs() < in_step(block), "block {block}: the line is {ahead:.2} s ahead of the game after the return");
            }
        });
    }

    /// Leaving and coming back as the Mac does it in full screen (measured, work/smooth-test's 59 runs): the window
    /// said off the screen while the screen's clock still calls, a gap, a burst of calls, then nothing; back, a call,
    /// a gap, calls again, and only then the window said shown. One hold, silent from the guard until the window is
    /// shown again, and the line where the game is after: also when the gap before the burst is long enough to stand
    /// still in (work/window-proof's runs: a gap of 0.57 to 0.64 s, then six calls, brought the sound back for about
    /// 0.57 s between two holds).
    #[test]
    fn leaving_and_coming_back_as_the_mac_does() {
        within(120, || {
            for block in [64usize, 512, 4096] {
                // Off the screen at 1 s; the clock calls until 1.3, again after `gap` for 0.4 s, then not until 6.0;
                // a call at 6.0, none until 6.1, the window said shown at 6.13.
                for gap in [0.4, 0.7] {
                    let last = 1.3 + gap + 0.4;
                    let stops = [(1.3, 1.3 + gap), (last, 6.0), (6.02, 6.1)];
                    let (sound, game) = run(block, 7.0, &stops, &[(1.0, 6.13)], true);
                    // Still from the first stop past the guard: the burst after it, and the calls on the way back
                    // before the window is said shown, keep the sound still.
                    let first = if gap > f64::from(GUARD_FRAMES) * GAME_FRAME.as_secs_f64() { 1.3 } else { last };
                    let away = loudest(&sound[at(first + guard_and_blocks(block))..at(6.13)]);
                    assert_eq!(away, 0.0, "block {block}, gap {gap}: silence while the game is away, one hold");
                    assert!(loudest(&sound[at(6.2)..at(7.0)]) > 0.2, "block {block}, gap {gap}: heard again");
                    let ahead = line_ahead(&sound, game);
                    assert!(ahead.abs() < in_step(block), "block {block}, gap {gap}: the line is {ahead:.3} s ahead of the game after the return");
                    // Before the hold: the sound played on alone, the line seconds ahead.
                    if block == 512 {
                        let (alone, game) = run(block, 7.0, &stops, &[(1.0, 6.13)], false);
                        assert!(line_ahead(&alone, game) > 4.0);
                    }
                }
            }
        });
    }

    /// A game that runs in step though the Mac still calls its window off the screen is heard again once it has caught
    /// up with what the sound played alone (about the guard's time), the line where the game is (a window that is shown
    /// while the Mac says otherwise).
    #[test]
    fn a_game_running_off_the_screen_is_heard_again() {
        within(120, || {
            for block in [64usize, 512, 4096] {
                // Away from 1 s (no step, the window off the screen); the steps again from 4 s, the window still said off
                // the screen until 8 s.
                let (sound, game) = run(block, 8.0, &[(1.0, 4.0)], &[(1.0, 8.0)], true);
                assert_eq!(loudest(&sound[at(1.0 + guard_and_blocks(block))..at(4.0)]), 0.0, "block {block}: silence while away");
                let back = 4.0 + guard_and_blocks(block) + GAME_FRAME.as_secs_f64();
                assert!(loudest(&sound[at(back)..at(8.0)]) > 0.2, "block {block}: heard again");
                let ahead = line_ahead(&sound, game);
                assert!(ahead.abs() < in_step(block), "block {block}: the line is {ahead:.3} s ahead of the game");
            }
        });
    }

    /// Standing still, the steps that come while the window is still said off the screen are the game catching up with
    /// what the sound played alone; once it has, the sound goes on with it, wherever the window is said to be: held
    /// longer, the sound would stay behind the game from then on (a review's probe of d5fb7fa5: steps called off the
    /// screen with a 50 ms stop every 0.3 s for 2 s left the line 1.2 s behind). The stops after that are played
    /// through, as late steps on the screen.
    #[test]
    fn the_sound_is_never_left_behind_the_game() {
        within(120, || {
            for block in [64usize, 512, 4096] {
                // Away from 1 s (no step, the window off the screen); from 3 s the steps again, still called off the
                // screen until 5 s, a 50 ms stop every 0.3 s; shown from 5 s.
                let mut stops = vec![(1.0, 3.0)];
                stops.extend((0..7).map(|k| (3.25 + 0.3 * f64::from(k), 3.3 + 0.3 * f64::from(k))));
                let (sound, game) = run(block, 6.0, &stops, &[(1.0, 5.0)], true);
                assert_eq!(loudest(&sound[at(1.0 + guard_and_blocks(block))..at(3.0)]), 0.0, "block {block}: silence while away");
                assert!(loudest(&sound[at(5.2)..at(6.0)]) > 0.2, "block {block}: heard again");
                let ahead = line_ahead(&sound, game);
                assert!(ahead > -in_step(block), "block {block}: the line is {:.3} s behind the game", -ahead);
                assert!(ahead < 7.0 * 0.05 + in_step(block), "block {block}: the line is {ahead:.3} s ahead of the game");
            }
        });
    }

    /// Only what the sound played alone on the way out is made up. A game that ran on for seconds while the Mac called
    /// its window off the screen, a step late now and then (played through, as on the screen), then really away: the
    /// line goes back by the last stop alone, and stands ahead by the two late steps as it would on the screen.
    #[test]
    fn only_the_way_out_is_made_up() {
        within(120, || {
            for block in [64usize, 512, 4096] {
                // Called off the screen from 1 s; steps 0.2 s late at 1.5 and at 2.5; away from 4 s to 7 s.
                let stops = [(1.5, 1.7), (2.5, 2.7), (4.0, 7.0)];
                let (sound, game) = run(block, 8.0, &stops, &[(1.0, 7.0)], true);
                assert_eq!(loudest(&sound[at(4.0 + guard_and_blocks(block))..at(7.0)]), 0.0, "block {block}: silence while away");
                let ahead = line_ahead(&sound, game);
                assert!((ahead - 0.4).abs() < in_step(block), "block {block}: the line is {ahead:.3} s ahead of the game");
            }
        });
    }

    /// The usual run is untouched, sample for sample: with the window on the screen no stall of the steps holds the
    /// sound (a late picture is never heard); a game stepping on while the Mac calls its window off the screen plays
    /// on; and so does one that is late in such a moment (the longest measured: 0.4 s off the screen, a step 0.28 s
    /// late in it).
    #[test]
    fn nothing_changes_while_the_game_runs() {
        within(120, || {
            for block in [64usize, 512, 4096] {
                let plain = |stops: &[(f64, f64)]| run(block, 3.5, stops, &[], false);
                // A 1.5 s stall of the steps with the window on the screen all along.
                let stall = [(1.0, 2.5)];
                assert!(run(block, 3.5, &stall, &[], true) == plain(&stall), "block {block}: a stall on the screen");
                // The window called off the screen from 1 s to 2.5 s, the steps never stopping.
                assert!(run(block, 3.5, &[], &[(1.0, 2.5)], true) == plain(&[]), "block {block}: off the screen, still stepping");
                // Called off the screen for 0.4 s, a step 0.3 s late in it.
                let late = [(1.05, 1.35)];
                assert!(run(block, 3.5, &late, &[(1.0, 1.4)], true) == plain(&late), "block {block}: late for a moment off the screen");
                // The Mac's own change of full screen: no step for 0.55 s (past the guard), the window not said off
                // the screen in it (platform mac.rs `FullScreenChange`).
                let change = [(1.2, 1.75)];
                assert!(run(block, 3.5, &change, &[], true) == plain(&change), "block {block}: a change of full screen");
            }
        });
    }

    /// The fade is one straight line to silence and one back, whatever the blocks' sizes, and ends exactly at the
    /// level it goes to (so the usual run after it is the plain one again).
    #[test]
    fn the_fade() {
        for block in [1usize, 7, 64, 512, 4096] {
            let mut hold = Hold::new(RATE, GAME_FRAME);
            assert_eq!(hold.block(false, 1, block), Block::Play);
            // The blocks' levels until `until` is answered.
            let blocks = |hold: &mut Hold, off: bool, steps: u32, until: Block| {
                let mut levels = Vec::new();
                for _ in 0..1_000_000 {
                    match hold.block(off, steps, block) {
                        b if b == until => return levels,
                        Block::Fade { from, by } => levels.extend((0..block).map(|k| (from + by * k as f32).clamp(0.0, 1.0))),
                        Block::Play => levels.extend(std::iter::repeat_n(1.0, block)),
                        Block::Still => levels.extend(std::iter::repeat_n(0.0, block)),
                    }
                }
                panic!("block {block}: never {until:?}");
            };
            // Off the screen and no step: after the guard, one line down to silence.
            let levels = blocks(&mut hold, true, 0, Block::Still);
            let played = levels.len() as f64 / f64::from(RATE);
            assert!(played <= guard_and_blocks(block), "block {block}: {played} s played on after the last step");
            assert!(levels.windows(2).all(|w| w[1] <= w[0] && w[0] - w[1] < 0.003), "block {block}: one line down");
            // Standing still for as long as no step comes, wherever the window is said to be.
            assert_eq!(hold.block(false, 0, block), Block::Still);
            assert_eq!(hold.take_back(), None);
            // A step while the window is still said off the screen: still.
            assert_eq!(hold.block(true, 1, block), Block::Still);
            assert_eq!(hold.take_back(), None);
            // A step with the window on the screen: one line up, the streams first back by what played alone (the
            // guard and the fade, less the two steps' frames), then the plain run.
            let levels = blocks(&mut hold, false, 1, Block::Play);
            let back = hold.take_back().expect("going on") as f64 / f64::from(RATE);
            assert!((back - (played - 2.0 * GAME_FRAME.as_secs_f64())).abs() <= (block + 1) as f64 / f64::from(RATE), "block {block}: back {back} s of {played} s");
            assert!(levels.windows(2).all(|w| w[1] >= w[0] && w[1] - w[0] < 0.003), "block {block}: one line up");
            assert!(levels.len() as f64 / f64::from(RATE) <= FADE.as_secs_f64() + block as f64 / f64::from(RATE));
        }
    }
}
