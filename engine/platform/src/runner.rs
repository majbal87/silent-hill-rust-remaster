// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The loop as plain logic: each screen callback reads the controllers, runs every due game frame one at a time,
//! hands over the scene when a step drew, and draws the last two steps blended at the time the picture will be shown.
//! A step that asks for a picture of its own is drawn before the next step runs (the rest run at the next callback).
//! It reads no clock itself: the same callbacks, controllers and game give the same game frames, steps and blends.

use std::time::Duration;

use engine::controller::PadFrame;
use engine::pace::{FrameClock, Pace};
use engine::scene::{Frame, Frames};

use crate::controllers::KeyChange;
use crate::counters::Counters;

/// One screen callback, both times on the screen's own clock from any start: when it came (the controllers are read
/// now) and when the picture it draws will be shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Callback {
    pub now: Duration,
    pub show_at: Duration,
}

/// The controllers, read once a callback just before the due game frames run: one `PadFrame` per controller, the
/// player's first (Part 5 fills it on the Mac).
pub trait Controllers {
    /// `pads` comes cleared; push one frame per connected controller.
    fn read(&mut self, pads: &mut Vec<PadFrame>);

    /// A change on the window's keyboard, as it comes (controllers that take the keyboard keep it for the next read).
    fn key(&mut self, _change: KeyChange) {}

    /// The app came to the front (true) or another app did (false), as the window tells it, also while no callback
    /// comes. Controllers that play the game's rumble hold the player's controller only while the app is in front.
    fn front(&mut self, _in_front: bool) {}
}

/// No controller connected.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoControllers;

impl Controllers for NoControllers {
    fn read(&mut self, _pads: &mut Vec<PadFrame>) {}
}

/// What one game step did: drew a new picture (its scene is handed over), or changed nothing (the last one stays).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stepped {
    Drew,
    Same,
}

/// What a game step is handed: the pace (one game frame passed since the last step), the scene to fill with what
/// exists this step, and the controllers read at this callback. The app builds the game's services around them.
pub struct GameFrame<'a> {
    pub pace: &'a mut Pace,
    pub scene: &'a mut Frame,
    pub pads: &'a [PadFrame],
}

/// The game's step, once per game frame (the app's: the engine never depends on the game).
pub trait Game {
    fn step(&mut self, frame: GameFrame<'_>) -> Stepped;

    /// Whether the next step can run now without waiting at its start (a window's game waits for its loads aside: app
    /// play.rs); until it can, no step runs and the pictures go on as they were.
    fn ready(&mut self) -> bool {
        true
    }
}

impl<F: FnMut(GameFrame<'_>) -> Stepped> Game for F {
    fn step(&mut self, frame: GameFrame<'_>) -> Stepped {
        self(frame)
    }
}

/// What the drawing is handed each callback: the last two steps' scenes, how far from the previous to the current one
/// the picture stands (0 ..= 1, see `Frames::blend_into`; cuts snap there), and when it will be shown.
pub struct Picture<'a> {
    pub frames: &'a Frames,
    pub t: f32,
    pub show_at: Duration,
    /// A step drew at this callback (a new scene was handed over).
    pub new_step: bool,
}

/// The drawing (the renderer fills it): draws the picture and presents it for `show_at`. Each step's own scene is
/// shown to it as the step hands it over (`handed_over`), before the next step runs: what the step asked of its
/// picture is answered there (`scene::Frame::sight`), of the step itself, never of a blend between steps.
pub trait Draw {
    fn draw(&mut self, picture: Picture<'_>);
    fn handed_over(&mut self, _frame: &Frame) {}
    /// The question the step's scene asks of its picture may be drawn now (`scene::Frame::sight`): once this round's
    /// picture is handed to the screen, or before another step runs in the same round. The next step reads the answer,
    /// so nothing of the game waits on when in the round it is asked, and the picture never waits for it.
    fn asked(&mut self, _frame: &Frame) {}
    /// Whether the drawing can draw this step's scene now, nothing made for it (the window: a scene seen through the
    /// camera once every program its settings can ask is made, gpu `Renderer::ready_for`). Not yet: the scene is kept,
    /// offered again at each callback, no step runs meanwhile and the pictures go on as they were: the game stays on
    /// its own last picture, shown every refresh, as on a load.
    fn ready_for(&mut self, _frame: &Frame) -> bool {
        true
    }
}

impl<F: FnMut(Picture<'_>)> Draw for F {
    fn draw(&mut self, picture: Picture<'_>) {
        self(picture)
    }
}

/// What one callback did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    /// Game frames run (the game's step called once for each).
    pub game_frames: u32,
    /// Of them, the steps that drew.
    pub drew: u32,
    /// The blend handed to the drawing.
    pub t: f32,
}

/// The loop.
#[derive(Debug)]
pub struct Runner {
    clock: FrameClock,
    /// A counted pace: one frame counted before each step, so the game reads exactly one.
    pace: Pace,
    /// The scene the game fills; handed over when a step draws.
    scene: Frame,
    frames: Frames,
    pads: Vec<PadFrame>,
    /// The game frames (on the game's clock, dropped time taken out) of the previous and the current step that drew.
    drew_at: [Option<Duration>; 2],
    /// A step's scene the drawing was not ready for (`Draw::ready_for`), kept with its game frame's time.
    held: Option<Duration>,
    counters: Counters,
}

impl Default for Runner {
    fn default() -> Runner {
        Runner::new()
    }
}

impl Runner {
    /// The loop on the game's own clock.
    pub fn new() -> Runner {
        Runner::with_clock(FrameClock::game())
    }

    /// The loop on `clock` (a different catch-up, for measuring).
    pub fn with_clock(clock: FrameClock) -> Runner {
        Runner {
            clock,
            pace: Pace::counted(),
            scene: Frame::default(),
            frames: Frames::new(),
            pads: Vec::new(),
            drew_at: [None, None],
            held: None,
            counters: Counters::default(),
        }
    }

    /// One screen callback: read the controllers, run every game frame due by the time the picture is shown (one
    /// game step each), hand over the scene of each step that drew, then draw the blend for the time it is shown.
    ///
    /// Frames due by the show time run now, a little before they are due (at most the screen's delay): the picture
    /// then shows every frame due when it appears, and the controllers are read as late as the screen allows. The
    /// screen's times only say where the game's clock stands; the clock alone decides how many frames are due.
    pub fn frame<C, G, D>(&mut self, at: Callback, controllers: &mut C, game: &mut G, draw: &mut D) -> Shown
    where
        C: Controllers + ?Sized,
        G: Game + ?Sized,
        D: Draw + ?Sized,
    {
        self.pads.clear();
        controllers.read(&mut self.pads);
        self.counters.callback(at);

        let (mut ran, mut drew) = (0u32, 0u32);
        // The newest scene's question is still to be asked (`Draw::asked`).
        let mut ask = false;
        // A scene kept for the drawing: handed over once it is ready for it; until then no step runs (the clock, behind,
        // restarts from now at the next step, as after any stall) and the pictures go on as they were.
        if let Some(frame_at) = self.held {
            if !draw.ready_for(&self.scene) {
                self.counters.ran(0, 0);
                let t = self.blend_at(at.show_at);
                draw.draw(Picture { frames: &self.frames, t, show_at: at.show_at, new_step: false });
                return Shown { game_frames: 0, drew: 0, t };
            }
            self.held = None;
            self.frames.hand_over(&mut self.scene);
            draw.handed_over(self.frames.current());
            ask = true;
            self.drew_at = [self.drew_at[1], Some(frame_at)];
            drew += 1;
        }
        // A step that asks for a picture of its own (`Frame::asks_its_own_picture`) is drawn before the next step runs:
        // the steps due after it run at the next callback (the clock, a frame behind, catches up there).
        let mut own_picture = drew > 0 && self.frames.current().asks_its_own_picture();
        while !own_picture {
            let due = self.clock.next_due();
            // A step that would wait at its start waits for a later callback instead, the screen going on meanwhile
            // (the clock, behind, catches up or restarts from now, as after any stall).
            if !game.ready() || !self.clock.take_due(at.show_at) {
                break;
            }
            let frame_at = self.clock.next_due().expect("a frame taken sets the next") - self.clock.period();
            // Fallen too far behind, the clock restarted from now: the time between is dropped, and taken out of the
            // steps' times too, so the blend goes on as if the stall never was.
            if let Some(due) = due.filter(|&due| frame_at > due) {
                let dropped = frame_at - due;
                for t in self.drew_at.iter_mut().flatten() {
                    *t += dropped;
                }
                self.counters.dropped(dropped);
            }
            if std::mem::take(&mut ask) {
                draw.asked(self.frames.current());
            }
            self.pace.wait_frame();
            ran += 1;
            let stepped = game.step(GameFrame { pace: &mut self.pace, scene: &mut self.scene, pads: &self.pads });
            if stepped == Stepped::Drew {
                if !draw.ready_for(&self.scene) {
                    self.held = Some(frame_at);
                    break;
                }
                self.frames.hand_over(&mut self.scene);
                draw.handed_over(self.frames.current());
                ask = true;
                self.drew_at = [self.drew_at[1], Some(frame_at)];
                drew += 1;
                own_picture = self.frames.current().asks_its_own_picture();
            }
        }
        self.counters.ran(ran, drew);

        let t = self.blend_at(at.show_at);
        draw.draw(Picture { frames: &self.frames, t, show_at: at.show_at, new_step: drew > 0 });
        if ask {
            draw.asked(self.frames.current());
        }
        Shown { game_frames: ran, drew, t }
    }

    /// How far from the previous step that drew to the current one the picture at `show_at` stands: the time since
    /// the current step over the time between the two (the blend runs one step behind, so it reaches the current step
    /// as the next one is due). Before two steps drew: the current one (1).
    fn blend_at(&self, show_at: Duration) -> f32 {
        match self.drew_at {
            [Some(previous), Some(current)] if current > previous => {
                let since = show_at.saturating_sub(current).as_nanos() as f64;
                let between = (current - previous).as_nanos() as f64;
                (since / between).clamp(0.0, 1.0) as f32
            }
            _ => 1.0,
        }
    }

    /// What the loop has counted so far.
    pub fn counters(&self) -> &Counters {
        &self.counters
    }

    /// The last two steps' scenes.
    pub fn frames(&self) -> &Frames {
        &self.frames
    }

    /// The game's clock.
    pub fn clock(&self) -> &FrameClock {
        &self.clock
    }
}
