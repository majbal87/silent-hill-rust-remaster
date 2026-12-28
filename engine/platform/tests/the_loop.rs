// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The loop, headless: a fake screen clock (60, 120 and 59.94 a second, and irregular callbacks) drives the `Runner`
//! with a stand-in game that steps as the game's own rules do (a tick every two game frames in play, every one in
//! menus) and hands over a camera that moves one metre a tick. No window, no clock read: every run gives the same
//! answer, and each test ends on its own (a bounded number of callbacks).

use std::time::Duration;

use engine::controller::{Buttons, PadFrame};
use engine::pace::GAME_FRAME;
use engine::scene::Frame;
use platform::{Callback, Controllers, Game, GameFrame, NoControllers, Picture, Runner, Shown, Stepped};

const P: u64 = 16_717_562;

fn ns(v: u64) -> Duration {
    Duration::from_nanos(v)
}

/// A stand-in for the game: a tick every `least` game frames (2 in play, 1 in menus), the camera one metre further
/// each tick, a camera cut on tick `cut_at`. It checks it is handed one frame a step, and keeps what it saw.
struct Stand {
    least: u32,
    counted: u32,
    ticks: u32,
    frames: u64,
    cut_at: Option<u32>,
    /// The first controller's buttons seen at each game frame.
    seen: Vec<u32>,
}

impl Stand {
    fn new(least: u32) -> Stand {
        Stand { least, counted: 0, ticks: 0, frames: 0, cut_at: None, seen: Vec::new() }
    }
}

impl Game for Stand {
    fn step(&mut self, f: GameFrame<'_>) -> Stepped {
        assert_eq!(f.pace.frames_since_last(), 1, "one game frame a step");
        self.frames += 1;
        self.seen.push(f.pads.first().map_or(0, |p| p.buttons.0));
        self.counted += 1;
        if self.counted < self.least {
            return Stepped::Same;
        }
        self.counted = 0;
        self.ticks += 1;
        // The view handed as the game hands it: the camera on the game's logical screen.
        f.scene.camera.screen = [320.0, 224.0];
        f.scene.camera.world.translation[0] = self.ticks as f32;
        f.scene.camera.cut = self.cut_at == Some(self.ticks);
        Stepped::Drew
    }
}

/// A controller whose buttons are the number of reads so far.
#[derive(Default)]
struct Counting {
    reads: u32,
}

impl Controllers for Counting {
    fn read(&mut self, pads: &mut Vec<PadFrame>) {
        self.reads += 1;
        pads.push(PadFrame { buttons: Buttons(self.reads), ..PadFrame::default() });
    }
}

/// A screen at `hertz` for `seconds`, each picture shown `delay` after its callback.
fn screen(hertz: f64, seconds: f64, delay: Duration) -> Vec<Callback> {
    let count = (hertz * seconds) as u64;
    (0..=count)
        .map(|i| {
            let now = ns((i as f64 * 1e9 / hertz).round() as u64);
            Callback { now, show_at: now + delay }
        })
        .collect()
}

/// Irregular callbacks: gaps from 1 to 30 ms, a late one now and then (35 to 55 ms: caught up, never 4 frames behind), and one long stall
/// (2 s: the time dropped). The same numbers every run (a fixed sequence).
fn irregular(count: usize) -> Vec<Callback> {
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut now = ns(1_000_000_000);
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let r = next();
        let gap = if i == count / 2 {
            2_000_000_000
        } else if r % 50 == 0 {
            35_000_000 + r % 20_000_000
        } else {
            1_000_000 + r % 29_000_000
        };
        now += ns(gap);
        // The screen shows its pictures in order: each a little after the one before at least.
        let delay = ns(4_000_000 + (r >> 20) % 8_000_000);
        let show_at = out.last().map_or(now + delay, |c: &Callback| (now + delay).max(c.show_at + ns(1_000_000)));
        out.push(Callback { now, show_at });
    }
    out
}

/// The camera's place in the picture each callback draws (blended by the scene's own rule), with what it did.
fn run(runner: &mut Runner, game: &mut Stand, controllers: &mut dyn Controllers, at: &[Callback]) -> Vec<(Shown, f32)> {
    let mut out = Vec::with_capacity(at.len());
    let mut blended = Frame::default();
    for &cb in at {
        let mut x = f32::NAN;
        let mut draw = |p: Picture<'_>| {
            assert_eq!(p.show_at, cb.show_at);
            p.frames.blend_into(p.t, &mut blended);
            x = blended.camera.world.translation[0];
        };
        let shown = runner.frame(cb, controllers, game, &mut draw);
        out.push((shown, x));
    }
    out
}

/// Over ten minutes at 60, 120 and 59.94 a second: every game frame due by the last picture runs once, none lost or
/// doubled (59.8173 a second exactly, on the clock's grid), never two at one callback, and the game ticks at its own
/// pace (half the frames in play).
#[test]
fn the_games_pace_at_any_screen_rate() {
    for hertz in [60.0, 120.0, 60_000.0 / 1001.0] {
        let at = screen(hertz, 600.0, ns(8_000_000));
        let (mut runner, mut game) = (Runner::new(), Stand::new(2));
        run(&mut runner, &mut game, &mut NoControllers, &at);
        let c = runner.counters();
        let span = (at.last().unwrap().show_at - at[0].show_at).as_nanos() as u64;
        assert_eq!(c.game_frames, span / P + 1, "{hertz} Hz");
        assert_eq!(game.frames, c.game_frames);
        assert_eq!(game.ticks as u64, c.game_frames / 2, "{hertz} Hz: a tick every two frames in play");
        assert_eq!(c.steps_drew, game.ticks as u64);
        assert_eq!((c.most_frames_at_once, c.catch_ups, c.restarts), (1, 0, 0), "{hertz} Hz");
        let rate = c.frames_a_second().unwrap();
        assert!((rate - 1e9 / P as f64).abs() < 1e-3, "{hertz} Hz: {rate}");
        assert!((rate - 59.8173).abs() < 1e-3, "{hertz} Hz: {rate}");
        assert_eq!(c.callbacks, at.len() as u64);
    }
}

/// Irregular callbacks: frames run two or more at once only when a callback came more than a game frame late
/// (catching up), a stall drops its time once, and the frames run plus the time dropped account for the whole span.
#[test]
fn irregular_callbacks_catch_up_and_drop_a_stall() {
    let at = irregular(20_000);
    let (mut runner, mut game) = (Runner::new(), Stand::new(2));
    let shown = run(&mut runner, &mut game, &mut NoControllers, &at);
    let mut catch_ups = 0;
    for i in 1..at.len() {
        let late = at[i].show_at - at[i - 1].show_at;
        if shown[i].0.game_frames > 1 {
            catch_ups += 1;
            assert!(late > GAME_FRAME, "callback {i}: {} frames after {late:?}", shown[i].0.game_frames);
        }
        assert!(shown[i].0.game_frames <= 5, "at most the frame due and 4 behind");
    }
    let c = runner.counters().clone();
    assert!(catch_ups > 0);
    assert_eq!(c.catch_ups, catch_ups);
    assert_eq!(c.restarts, 1);
    assert!(c.time_dropped > ns(1_900_000_000) && c.time_dropped < ns(2_100_000_000), "{:?}", c.time_dropped);
    // The next frame due is the first's time, plus a frame for each run, plus the time dropped.
    let first = at[0].show_at;
    let next = first + ns(c.game_frames * P) + c.time_dropped;
    assert_eq!(runner.clock().next_due(), Some(next));
    let last = at.last().unwrap().show_at;
    assert!(last < next && last + GAME_FRAME >= next);
}

/// The blend moves smoothly: at a steady screen, the camera in each picture moves the same amount per refresh (it
/// runs exactly one step behind the game, on the game's clock), t stays within 0 ..= 1, and rises between steps.
#[test]
fn the_blend_moves_smoothly() {
    for hertz in [60.0, 120.0, 60_000.0 / 1001.0] {
        for least in [1u32, 2] {
            let at = screen(hertz, 20.0, ns(8_000_000));
            let (mut runner, mut game) = (Runner::new(), Stand::new(least));
            let shown = run(&mut runner, &mut game, &mut NoControllers, &at);
            let tick = least as f64 * P as f64;
            let mut t_last = f32::NAN;
            for i in 1..shown.len() {
                let (s, x) = shown[i];
                assert!((0.0..=1.0).contains(&s.t), "{hertz} Hz: t {}", s.t);
                // From the third step on, both steps exist and the blend is linear in the show time.
                if game_ticks_by(&shown[..i]) >= 3 {
                    let dx = (x - shown[i - 1].1) as f64;
                    // One metre a tick: the picture moves the time between the two show times over a tick's length.
                    let dt = (at[i].show_at - at[i - 1].show_at).as_nanos() as f64 / tick;
                    assert!((dx - dt).abs() < 2e-3, "{hertz} Hz, {least} a tick, callback {i}: moved {dx}, expected {dt}");
                    if s.drew == 0 {
                        assert!(s.t >= t_last, "t rises between steps");
                    }
                }
                t_last = s.t;
            }
        }
    }
}

fn game_ticks_by(shown: &[(Shown, f32)]) -> u32 {
    shown.iter().map(|(s, _)| s.drew).sum()
}

/// A camera cut snaps: while the cut step is the current one, the picture shows it exactly, never a blend from the
/// step before; the step after blends from it again.
#[test]
fn cuts_snap() {
    let at = screen(120.0, 5.0, ns(8_000_000));
    let (mut runner, mut game) = (Runner::new(), Stand::new(2));
    game.cut_at = Some(50);
    let mut snapped = 0;
    let mut blended_after = 0;
    let mut blended = Frame::default();
    for &cb in &at {
        let mut draw = |p: Picture<'_>| {
            p.frames.blend_into(p.t, &mut blended);
            let (current, x) = (p.frames.current().camera.world.translation[0], blended.camera.world.translation[0]);
            if current == 50.0 {
                assert_eq!(x, 50.0, "the cut is shown as it is");
                snapped += 1;
            } else if current == 51.0 && p.t > 0.0 && p.t < 1.0 {
                assert!(x > 50.0 && x < 51.0);
                blended_after += 1;
            }
        };
        runner.frame(cb, &mut NoControllers, &mut game, &mut draw);
    }
    assert!(snapped >= 3 && blended_after >= 3, "{snapped} {blended_after}");
}

/// A long stall: the picture never jumps back, and after it the blend goes on one step behind as before.
#[test]
fn a_stall_never_moves_the_picture_back() {
    let mut at = screen(120.0, 3.0, ns(8_000_000));
    let stall = ns(5_000_000_000);
    let later: Vec<Callback> = screen(120.0, 3.0, ns(8_000_000))
        .into_iter()
        .map(|c| Callback { now: c.now + stall + ns(3_000_000_000), show_at: c.show_at + stall + ns(3_000_000_000) })
        .collect();
    at.extend(later);
    let (mut runner, mut game) = (Runner::new(), Stand::new(2));
    let shown = run(&mut runner, &mut game, &mut NoControllers, &at);
    for i in 1..shown.len() {
        let dx = shown[i].1 - shown[i - 1].1;
        assert!(dx >= -1e-4, "callback {i}: moved back {dx}");
        assert!(dx <= 1.0, "callback {i}: jumped {dx}");
    }
    assert_eq!(runner.counters().restarts, 1);
}

/// The controllers are read once a callback, before its frames, and every frame of it sees that reading.
#[test]
fn the_controllers_are_read_before_the_frames() {
    let at = irregular(3_000);
    let (mut runner, mut game, mut pads) = (Runner::new(), Stand::new(2), Counting::default());
    let shown = run(&mut runner, &mut game, &mut pads, &at);
    assert_eq!(pads.reads as usize, at.len());
    let mut frame = 0;
    for (i, (s, _)) in shown.iter().enumerate() {
        for _ in 0..s.game_frames {
            assert_eq!(game.seen[frame], i as u32 + 1, "frame {frame} at callback {i}");
            frame += 1;
        }
    }
    assert_eq!(frame, game.seen.len());
}

/// The same callbacks, controllers and game: the same frames, steps, blends and pictures, every run.
#[test]
fn the_same_every_run() {
    let at = irregular(10_000);
    let once = || {
        let (mut runner, mut game, mut pads) = (Runner::new(), Stand::new(2), Counting::default());
        let shown = run(&mut runner, &mut game, &mut pads, &at);
        let bits: Vec<(u32, u32, u32, u32)> =
            shown.iter().map(|(s, x)| (s.game_frames, s.drew, s.t.to_bits(), x.to_bits())).collect();
        (bits, game.seen, runner.counters().clone())
    };
    let first = once();
    assert_eq!(first, once());
    assert!(first.0.iter().any(|b| b.0 > 1), "the run catches up somewhere");
}

/// The counters the measuring reads: the time from the controllers' read to the picture shown, and the rate between
/// two readings.
#[test]
fn the_counters() {
    let at = screen(120.0, 60.0, ns(8_333_333));
    let (mut runner, mut game) = (Runner::new(), Stand::new(1));
    let half = at.len() / 2;
    run(&mut runner, &mut game, &mut NoControllers, &at[..half]);
    let earlier = runner.counters().clone();
    run(&mut runner, &mut game, &mut NoControllers, &at[half..]);
    let c = runner.counters();
    assert_eq!(c.read_to_show.count, at.len() as u64);
    assert_eq!((c.read_to_show.least, c.read_to_show.most), (ns(8_333_333), ns(8_333_333)));
    assert_eq!(c.read_to_show.mean(), Some(ns(8_333_333)));
    let rate = c.frames_a_second_since(&earlier).unwrap();
    assert!((rate - 59.8173).abs() < 0.05, "{rate}");
    assert_eq!(c.steps_drew, c.game_frames, "a step a frame in menus");
    assert_eq!(c.first_show, Some(at[0].show_at));
}

/// Each step that draws hands its own scene to the drawing (`Draw::handed_over`) before the next step runs, never a
/// blend: at 60 and 120 a second and with irregular callbacks (frames caught up two or more at once), the drawing is
/// shown every step's scene once, in order, each right after its step.
#[test]
fn each_step_hands_its_own_scene_over_before_the_next() {
    use std::cell::RefCell;
    use std::rc::Rc;
    /// What happened, in order: a step that drew (its tick), a scene handed over (its camera's place).
    #[derive(Debug, PartialEq)]
    enum Event {
        Drew(u32),
        Handed(f32),
    }
    struct Logged<'a>(&'a mut Stand, Rc<RefCell<Vec<Event>>>);
    impl Game for Logged<'_> {
        fn step(&mut self, f: GameFrame<'_>) -> Stepped {
            let stepped = self.0.step(f);
            if stepped == Stepped::Drew {
                self.1.borrow_mut().push(Event::Drew(self.0.ticks));
            }
            stepped
        }
    }
    struct Drawing(Rc<RefCell<Vec<Event>>>);
    impl platform::Draw for Drawing {
        fn draw(&mut self, _picture: Picture<'_>) {}
        fn handed_over(&mut self, frame: &Frame) {
            self.0.borrow_mut().push(Event::Handed(frame.camera.world.translation[0]));
        }
    }
    for at in [screen(60.0, 60.0, ns(8_000_000)), screen(120.0, 60.0, ns(8_000_000)), irregular(4_000)] {
        let log = Rc::new(RefCell::new(Vec::new()));
        let (mut runner, mut stand) = (Runner::new(), Stand::new(2));
        let mut game = Logged(&mut stand, log.clone());
        let mut drawing = Drawing(log.clone());
        for &cb in &at {
            runner.frame(cb, &mut NoControllers, &mut game, &mut drawing);
        }
        let log = log.borrow();
        assert!(runner.counters().most_frames_at_once >= 1 && !log.is_empty());
        for pair in log.chunks(2) {
            let Event::Drew(tick) = pair[0] else { panic!("a scene handed over with no step: {pair:?}") };
            assert_eq!(pair.get(1), Some(&Event::Handed(tick as f32)), "step {tick}'s own scene, right after it");
        }
        assert_eq!(log.len(), 2 * stand.ticks as usize);
    }
}

/// The question a step's scene asks of its picture (`Draw::asked`) is asked once a step, of the step's own scene, before
/// the next step runs, and after the picture of its round where no other step runs in it: the picture never waits for it.
#[test]
fn each_steps_question_is_asked_after_the_picture_and_before_the_next_step() {
    use std::cell::RefCell;
    use std::rc::Rc;
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Event {
        Drew(u32),
        /// A game frame between two pictures of the game's.
        Same,
        Pictured,
        Asked(f32),
    }
    type Log = Rc<RefCell<Vec<Event>>>;
    struct Logged(Stand, Log);
    impl Game for Logged {
        fn step(&mut self, f: GameFrame<'_>) -> Stepped {
            let stepped = self.0.step(f);
            self.1.borrow_mut().push(if stepped == Stepped::Drew { Event::Drew(self.0.ticks) } else { Event::Same });
            stepped
        }
    }
    struct Drawing(Log);
    impl platform::Draw for Drawing {
        fn draw(&mut self, _picture: Picture<'_>) {
            self.0.borrow_mut().push(Event::Pictured);
        }
        fn asked(&mut self, frame: &Frame) {
            self.0.borrow_mut().push(Event::Asked(frame.camera.world.translation[0]));
        }
    }
    for at in [screen(30.0, 60.0, ns(8_000_000)), screen(120.0, 60.0, ns(8_000_000)), irregular(4_000)] {
        let log = Log::default();
        let (mut runner, mut game, mut drawing) = (Runner::new(), Logged(Stand::new(2), log.clone()), Drawing(log.clone()));
        for &cb in &at {
            let from = log.borrow().len();
            runner.frame(cb, &mut NoControllers, &mut game, &mut drawing);
            let round = log.borrow()[from..].to_vec();
            let (mut want, mut ask) = (Vec::new(), None);
            for &step in round.iter().filter(|e| matches!(e, Event::Drew(_) | Event::Same)) {
                want.extend(ask.take());
                want.push(step);
                if let Event::Drew(t) = step {
                    ask = Some(Event::Asked(t as f32));
                }
            }
            want.push(Event::Pictured);
            want.extend(ask);
            assert_eq!(round, want);
        }
        assert!(game.0.ticks > 100);
    }
}

/// A step that asks for its own picture (its 3D picture kept: `Kept::Keep`; its own picture laid over itself, its
/// camera having cut: `Feedback::own`) is drawn, whatever the screen's rate: at Frame Rate 30 two steps run at a
/// callback in a scene (a tick every game frame), and such a step is never the first of the two, left undrawn. The
/// game keeps its own pace all the same: every game frame due by the last picture runs once.
#[test]
fn a_step_that_asks_its_own_picture_is_drawn_at_any_rate() {
    use engine::scene::{Feedback, Kept};
    /// A scene: a tick every game frame; on tick `at` it asks for its own picture, on the later ones for the kept or
    /// the last picture laid.
    struct Asks {
        ticks: u32,
        at: u32,
        own: bool,
    }
    impl Game for Asks {
        fn step(&mut self, f: GameFrame<'_>) -> Stepped {
            self.ticks += 1;
            f.scene.camera.screen = [320.0, 224.0];
            f.scene.camera.world.translation[0] = self.ticks as f32;
            if self.ticks >= self.at {
                let asks = self.ticks == self.at;
                if self.own {
                    f.scene.feedback = Some(Feedback { own: asks, ..Feedback::default() });
                } else {
                    f.scene.kept = Some(if asks { Kept::Keep } else { Kept::Lay { level: 64 } });
                }
            }
            Stepped::Drew
        }
    }
    for own in [false, true] {
        for hertz in [30.0, 60.0, 120.0] {
            for at in 10..14 {
                let callbacks = screen(hertz, 2.0, ns(8_000_000));
                let (mut runner, mut game) = (Runner::new(), Asks { ticks: 0, at, own });
                let mut asked = 0;
                let mut draw = |p: Picture<'_>| {
                    let c = p.frames.current();
                    if c.kept == Some(Kept::Keep) || c.feedback.is_some_and(|f| f.own) {
                        asked += 1;
                    }
                };
                for &cb in &callbacks {
                    runner.frame(cb, &mut NoControllers, &mut game, &mut draw);
                }
                assert!(asked >= 1, "{hertz} Hz, the step asking its own picture (own: {own}) is tick {at}: never drawn");
                let span = (callbacks.last().unwrap().show_at - callbacks[0].show_at).as_nanos() as u64;
                assert_eq!(runner.counters().game_frames, span / P + 1, "{hertz} Hz: the game's own pace");
            }
        }
    }
}
