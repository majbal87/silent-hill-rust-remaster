// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! Windows' controllers: the DualSense by cable or Bluetooth from its own report (`dualsenses`), every other controller
//! through SDL 3's gamepads (`pads`), and the keyboard through the window. The rumble goes to the player's controller,
//! the first that came: a DualSense gets the whole feel (`feel`, `dualsense`: its motors, light, R2, the grips on its
//! sound device (`cable`) or in Bluetooth's reports), any other its two motors, as on the Mac (mac.rs, whose rumble thread
//! this is, less Core Haptics: `Want`, `Recovery` and the thread's loop are its lines).
//!
//! What is Windows' own:
//! - The DualSense has one reader and one writer, this side: SDL is told never to touch one.
//! - The rumble thread waits on Windows' high-resolution timer (`wait`), and never for the controller's sound device,
//!   which opens on its own thread.
//! - Windows gives a program a controller's presses behind another program too; the game takes them only in front, as
//!   macOS gives them. The motors, the light and R2 are let go at once.
//! - The DualSense keeps R2's effect and its light when a program that dies has set them: a second process of the game's
//!   gives them back then (`let_go`).

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use engine::controller::{PadFrame, TriggerFeel};
use engine::controller_sound::Feed;

use super::dualsense::windows_side::Place;
use super::dualsense::{Reports, motor_bytes};
use super::feel::{Hand, Moment, Pass, Sound, Wireless};
use super::{KeyChange, Keyboard, Motors, Reader, Reading, RumbleTuning, Slots, Snapshot, Strengths, combine};
use crate::runner::Controllers;

mod cable;
mod dualsenses;
pub mod let_go;
mod pads;
mod wait;

use cable::Cable;
use dualsenses::DualSenses;
use let_go::LetGo;
use pads::Pads;
pub use wait::leave;
use wait::{Bell, Timer};

/// How often the rumble thread looks for its end, and how long the app's exit waits for it (a write to a controller that
/// just went can hold it a second).
const RUMBLE_LOOK: Duration = Duration::from_secs(1);
const RUMBLE_END_WAIT: Duration = Duration::from_millis(1500);
/// The wait before a failed rumble is made again: the first, and the longest.
const REMAKE_FIRST: Duration = Duration::from_secs(1);
const REMAKE_LONGEST: Duration = Duration::from_secs(64);

/// Which connected controller: a DualSense's connection (counted), or SDL's number of any other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    DualSense(usize),
    Pad(u32),
}

/// Windows' controllers and keyboard, and rumble to the player's controller.
pub struct WindowsControllers {
    feel: TriggerFeel,
    slots: Slots<Key, Reader>,
    dualsenses: DualSenses,
    pads: Pads,
    keyboard: Keyboard,
    hand: Rc<RefCell<Hand>>,
    rumble: Option<Rumble>,
    /// The window is in front (`front`; in front until the window says otherwise).
    in_front: bool,
    started: Instant,
    /// What each side last read, and the list of what is there (kept to spare new lists each call).
    seen: (Vec<dualsenses::Seen>, Vec<pads::Seen>),
    keys: Vec<Key>,
    controllers: Vec<Reading>,
    readings: Vec<Reading>,
}

impl WindowsControllers {
    /// The controllers read with `feel`; rumble by `tuning` (none: no rumble); `sound`: the game's sound for the
    /// controller (its speaker and grips, with the feel).
    pub fn new(feel: TriggerFeel, tuning: Option<RumbleTuning>, sound: Arc<Feed>) -> WindowsControllers {
        WindowsControllers::with(feel, tuning, sound, Pads::start())
    }

    fn with(feel: TriggerFeel, tuning: Option<RumbleTuning>, sound: Arc<Feed>, pads: Pads) -> WindowsControllers {
        WindowsControllers {
            feel,
            slots: Slots::default(),
            dualsenses: DualSenses::start(),
            pads,
            keyboard: Keyboard::default(),
            hand: Rc::new(RefCell::new(Hand::default())),
            rumble: tuning.map(|tuning| Rumble { tuning, sound, player: None, sent: None, thread: None }),
            in_front: true,
            started: Instant::now(),
            seen: Default::default(),
            keys: Vec::new(),
            controllers: Vec::new(),
            readings: Vec::new(),
        }
    }

    /// Where the app puts the game's motors and the feel after each step; the next call plays them.
    pub fn hand(&self) -> Rc<RefCell<Hand>> {
        self.hand.clone()
    }

    /// The last call's readings, one per frame handed to the game, in the same order.
    pub fn readings(&self) -> &[Reading] {
        &self.readings
    }

    /// Controllers connected at the last call (the keyboard not counted).
    pub fn connected(&self) -> usize {
        self.slots.len()
    }

    /// The game's motors to the player's controller, when they or the player's controller changed. With another program
    /// in front nothing goes to the controller: what the game hands over is taken and left (its tuning kept for later).
    fn rumble(&mut self) {
        let Some(r) = &mut self.rumble else { return };
        if !self.in_front {
            let mut hand = self.hand.borrow_mut();
            if let Some(tuning) = hand.tuning.take() {
                r.tuning = tuning;
            }
            return;
        }
        let key = self.slots.first().map(|(k, _)| k);
        // The rumble thread asked for the controller anew (its rumble failed): made again as for a new controller.
        if r.thread.as_ref().is_some_and(|t| t.asks.try_iter().count() > 0) {
            r.player = None;
        }
        if key != r.player {
            r.player = key;
            r.sent = None;
            let place = match key {
                Some(Key::DualSense(k)) => self.seen.0.iter().find(|s| s.key == k).map(|s| s.place.clone()),
                _ => None,
            };
            let out = place.map(|place| DualSense { place, reports: None, pass: Pass::default(), sound: Arc::new(Sound::new(r.sound.clone())), wireless: Wireless::default() });
            r.send(ToRumble::Player(out.map(Box::new)));
        }
        let mut hand = self.hand.borrow_mut();
        if let Some(tuning) = hand.tuning.take() {
            r.tuning = tuning;
        }
        let want = match r.player {
            Some(_) => Want { motors: hand.motors, strengths: r.tuning.strengths(hand.motors), feel: hand.feel, tuning: r.tuning },
            None => Want::still(r.tuning),
        };
        drop(hand);
        if r.sent != Some(want) {
            r.sent = Some(want);
            match r.player {
                Some(Key::Pad(id)) => self.pads.play(Some((id, want.strengths))),
                _ => {
                    self.pads.play(None);
                    r.send(ToRumble::Play(want));
                }
            }
        }
    }
}

impl Controllers for WindowsControllers {
    fn read(&mut self, pads: &mut Vec<PadFrame>) {
        let read_at = self.started.elapsed().as_secs_f64();
        self.dualsenses.seen(&mut self.seen.0);
        // (At the start the DualSenses' first look, a few ms, goes before the others, so a pretend pad another program
        // makes of a DualSense, Steam's among them, is never the player's in its place.)
        if self.dualsenses.looked() {
            self.pads.seen(&mut self.seen.1);
        }
        let (dualsenses, others) = &self.seen;
        self.keys.clear();
        self.keys.extend(dualsenses.iter().map(|s| Key::DualSense(s.key)).chain(others.iter().map(|s| Key::Pad(s.id))));
        let feel = self.feel;
        self.slots.follow(&self.keys, |_| Reader::new(feel));
        self.controllers.clear();
        for (key, reader) in self.slots.iter_mut() {
            let now = match key {
                Key::DualSense(k) => dualsenses.iter().find(|s| s.key == k).map(|s| (s.inputs(), s.changed)),
                Key::Pad(id) => others.iter().find(|s| s.id == id).map(|s| (s.inputs, s.changed)),
            };
            let Some((inputs, changed)) = now else { continue };
            // (Behind another program the controller is there but at rest, as macOS gives it.)
            let inputs = if self.in_front { inputs } else { Snapshot::default() };
            let event_at = changed.saturating_duration_since(self.started).as_secs_f64();
            self.controllers.push(Reading { frame: reader.frame(&inputs), event_at: Some(event_at), read_at });
        }
        let keyboard = Reading { frame: self.keyboard.frame(), event_at: self.keyboard.changed_at(), read_at };
        self.readings.clear();
        combine(&self.controllers, &keyboard, pads, &mut self.readings);
        self.rumble();
    }

    fn key(&mut self, change: KeyChange) {
        self.keyboard.change(change, self.started.elapsed().as_secs_f64());
    }

    /// Another program in front: the controller let go at once (the loop may not call again while the window is
    /// minimised). Back in front: the next call takes it as a newly connected controller.
    fn front(&mut self, in_front: bool) {
        if in_front == self.in_front {
            return;
        }
        self.in_front = in_front;
        if let Some(r) = &mut self.rumble {
            r.player = None;
            r.sent = None;
            if !in_front {
                r.send(ToRumble::Player(None));
                self.pads.play(None);
            }
        }
        self.pads.front(in_front);
    }
}

impl Drop for WindowsControllers {
    fn drop(&mut self) {
        if let Some(r) = &mut self.rumble {
            r.end();
        }
    }
}

// --- The rumble (mac.rs, less Core Haptics) ---

/// What the rumble thread is told: the DualSense to play on (none: no controller), and what to play.
enum ToRumble {
    Player(Option<Box<DualSense>>),
    Play(Want),
}

type Fault = String;

struct RumbleThread {
    to: Option<Sender<ToRumble>>,
    /// Raised with each message (and at the end): the thread waits on it and on its timer together.
    bell: Bell,
    ended: Receiver<()>,
    asks: Receiver<()>,
}

struct Rumble {
    tuning: RumbleTuning,
    sound: Arc<Feed>,
    player: Option<Key>,
    sent: Option<Want>,
    thread: Option<RumbleThread>,
}

impl Rumble {
    /// A message to the thread, started the first time there is something to rumble on.
    fn send(&mut self, m: ToRumble) {
        if self.thread.is_none() {
            if !matches!(m, ToRumble::Player(Some(_))) {
                return;
            }
            let Ok(bell) = Bell::new() else { return };
            let (to, from) = mpsc::channel();
            let (end, ended) = mpsc::channel();
            let (ask, asks) = mpsc::channel();
            let b = bell.clone();
            let started = std::thread::Builder::new().name("rumble".into()).spawn(move || {
                rumble_thread(from, ask, &b);
                let _ = end.send(());
            });
            if started.is_err() {
                return;
            }
            self.thread = Some(RumbleThread { to: Some(to), bell, ended, asks });
        }
        if let Some(t) = &self.thread {
            if let Some(to) = &t.to {
                let _ = to.send(m);
            }
            t.bell.ring();
        }
    }

    /// The motors still and the thread ended (waited for at most `RUMBLE_END_WAIT`).
    fn end(&mut self) {
        if let Some(mut t) = self.thread.take() {
            if let Some(to) = t.to.take() {
                let _ = to.send(ToRumble::Player(None));
            }
            t.bell.ring();
            let ended = t.ended.recv_timeout(RUMBLE_END_WAIT).is_ok();
            eprintln!("[rumble] the controller let go at the end: {}", if ended { "motors, light and R2 given back" } else { "NOT confirmed in time" });
        }
    }
}

/// The rumble thread: plays the latest want on the player's controller until the controllers are dropped. A rumble that
/// fails is let go, and asked for anew (`ask`) when `Recovery` says.
fn rumble_thread(from: Receiver<ToRumble>, ask: Sender<()>, bell: &Bell) {
    wait::on_time();
    let timer = Timer::new();
    let mut out: Option<Box<DualSense>> = None;
    let mut want = Want::still(RumbleTuning::OWNER);
    let mut recovery = Recovery::default();
    let mut cable = CableSlot::default();
    let mut let_go = LetGo::default();
    let mut wait = RUMBLE_LOOK;
    loop {
        // Everything waiting is taken; only the latest want matters.
        let mut first = from.try_recv();
        if matches!(first, Err(TryRecvError::Empty)) {
            timer.wait(bell, wait);
            first = from.try_recv();
        }
        let mut next = match first {
            Ok(m) => Some(m),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => break,
        };
        while let Some(m) = next {
            match m {
                ToRumble::Player(h) => {
                    if let Some(mut old) = out.take() {
                        old.stop();
                    }
                    cable.close();
                    let_go.holds(h.as_ref().map(|h| &h.place));
                    out = h;
                }
                ToRumble::Play(w) => want = w,
            }
            next = from.try_recv().ok();
        }
        let now = Instant::now();
        wait = RUMBLE_LOOK;
        let Some(h) = &mut out else {
            if recovery.due(now) {
                let _ = ask.send(());
            }
            continue;
        };
        match h.play(&want, now, &mut cable) {
            Ok(next) => {
                wait = next;
                if want.strengths != Strengths::STILL && recovery.worked() {
                    eprintln!("[rumble] the controller's rumble plays again");
                }
            }
            Err(fault) => {
                if recovery.failed(now) {
                    eprintln!("[rumble] the controller's rumble failed ({fault}): the game goes on without rumble until it is set up again");
                }
                if let Some(mut old) = out.take() {
                    old.stop();
                }
                cable.close();
                let_go.holds(None);
            }
        }
    }
    if let Some(mut h) = out {
        h.stop();
    }
    let_go.holds(None);
}

/// What to play: the game's motors, their strengths by the owner's tuning, the feel (none: the motors as before).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Want {
    motors: Motors,
    strengths: Strengths,
    feel: Option<Moment>,
    tuning: RumbleTuning,
}

impl Want {
    fn still(tuning: RumbleTuning) -> Want {
        Want { motors: Motors::default(), strengths: Strengths::STILL, feel: None, tuning }
    }
}

/// The DualSense's sound device on the cable, kept while the feel plays there; one that is not there, or went, is looked
/// for again (`cable` opens it on its own thread, so a look costs the pass nothing): soon at first, since Windows makes
/// it a moment after the controller itself, then every 2 seconds.
#[derive(Default)]
struct CableSlot {
    cable: Option<Cable>,
    look: Option<Instant>,
    tries: u32,
}

const SOON: (u32, Duration) = (12, Duration::from_millis(250));
const LATER: Duration = Duration::from_secs(2);

impl CableSlot {
    fn keep(&mut self, container: Option<u128>, sound: &Arc<Sound>, now: Instant) {
        if self.cable.as_ref().is_some_and(Cable::gone) {
            self.cable = None;
        }
        if self.playing() {
            self.tries = 0;
        }
        if self.cable.is_none() && self.look.is_none_or(|at| now >= at) {
            self.tries += 1;
            self.look = Some(now + if self.tries <= SOON.0 { SOON.1 } else { LATER });
            self.cable = Cable::open(container, sound);
            if self.tries == SOON.0 {
                eprintln!("[feel] the DualSense's sound device is not there (is it switched off in Windows' sound settings?): its speaker and the cable's grips are off");
            }
        }
    }

    fn close(&mut self) {
        *self = CableSlot::default();
    }

    fn playing(&self) -> bool {
        self.cable.as_ref().is_some_and(Cable::playing)
    }

    fn grips(&self) -> bool {
        self.cable.as_ref().is_some_and(Cable::grips)
    }
}

/// A DualSense's rumble: where it is, its output report (opened on the rumble thread, at the first pass), the feel's
/// pass, the grips' sound shared with the cable's player, Bluetooth's haptics reports.
struct DualSense {
    place: Place,
    reports: Option<Reports>,
    pass: Pass,
    sound: Arc<Sound>,
    wireless: Wireless,
}

impl DualSense {
    /// One pass: the feel when there is one (the report with its extras; the grips on the cable's sound device or in
    /// Bluetooth's reports), else the motors as before with what the feel set given back once. The time to the next
    /// pass.
    fn play(&mut self, want: &Want, now: Instant, cable: &mut CableSlot) -> Result<Duration, Fault> {
        if self.reports.is_none() {
            self.reports = Some(Reports::open_at(&self.place)?);
        }
        let Some(r) = self.reports.as_mut() else { return Ok(RUMBLE_LOOK) };
        let bluetooth = r.bluetooth();
        let Some(m) = &want.feel else {
            cable.close();
            self.sound.no_player();
            r.send(motor_bytes(want.strengths), self.pass.give_back())?;
            return Ok(RUMBLE_LOOK);
        };
        if bluetooth {
            cable.close();
        } else {
            cable.keep(self.place.container, &self.sound, now);
        }
        let grips = bluetooth || cable.grips();
        if !grips {
            self.sound.no_player();
        }
        let out = self.pass.step(want.motors, m, &want.tuning, &self.sound, cable.playing(), grips, now);
        r.send(out.motors, out.extras)?;
        let mut wait = out.wait;
        if bluetooth {
            for report in self.wireless.due(&self.sound, now) {
                r.haptics(&report)?;
            }
            if let Some(w) = self.wireless.wait(now) {
                wait = wait.min(w);
            }
        }
        Ok(wait)
    }

    fn stop(&mut self) {
        if let Some(r) = &mut self.reports {
            r.stop(self.pass.give_back());
        }
    }
}

/// When the rumble thread asks for the player's haptics anew after they failed: `REMAKE_FIRST` after the first
/// failure, twice as long after each failure since, at most `REMAKE_LONGEST`; once rumble plays, failures start over.
#[derive(Debug, Default)]
struct Recovery {
    failures: u32,
    ask_at: Option<Instant>,
}

impl Recovery {
    /// A failure at `now`; true for the first since rumble last played (the one logged).
    fn failed(&mut self, now: Instant) -> bool {
        self.failures += 1;
        let wait = REMAKE_FIRST.saturating_mul(1 << (self.failures - 1).min(31)).min(REMAKE_LONGEST);
        self.ask_at = Some(now + wait);
        self.failures == 1
    }

    /// Rumble played; true when it came back after failing.
    fn worked(&mut self) -> bool {
        let back = self.failures > 0;
        *self = Recovery::default();
        back
    }

    /// Whether to ask for the haptics anew at `now` (once for each failure).
    fn due(&mut self, now: Instant) -> bool {
        let due = self.ask_at.is_some_and(|at| now >= at);
        if due {
            self.ask_at = None;
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::controller::Buttons;
    use gamepads::stand_in;
    use winit::keyboard::KeyCode;

    fn read(c: &mut WindowsControllers) -> Vec<PadFrame> {
        let mut pads = Vec::new();
        c.read(&mut pads);
        pads
    }

    /// The controllers that are there are listed with rumble off, and the keyboard reaches the player's frame.
    #[test]
    fn lists_controllers_and_reads_the_keys() {
        let _one = pads::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut c = WindowsControllers::new(TriggerFeel::OWNER, None, Arc::default());
        c.key(KeyChange::Down(KeyCode::Enter));
        let pads = read(&mut c);
        assert_eq!(pads.len(), c.connected().max(1));
        assert_eq!(c.readings().len(), pads.len());
        assert!(pads[0].buttons.contains(Buttons::START));
        assert!(c.rumble.is_none());
    }

    /// A pad of another make is a player's: seen by the game, its motors at the tuning's strengths while the window is in
    /// front, still at once when another program comes in front, played again on return, still at the end. (Where a
    /// DualSense is connected it is the player's, the pad the second: then only its place is checked.)
    #[test]
    fn another_make_plays_as_on_the_mac() {
        let _one = pads::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        let (others, id) = pads::tests::with_a_stand_in();
        let mut c = WindowsControllers::with(TriggerFeel::OWNER, Some(RumbleTuning::OWNER), Arc::default(), others);
        c.rumble.as_mut().unwrap().tuning = RumbleTuning::OWNER;
        pads::tests::until("the DualSenses' look", || c.dualsenses.looked());
        let mut there = Vec::new();
        c.dualsenses.seen(&mut there);
        if !there.is_empty() {
            println!("a DualSense is connected: the motors not checked here (it would shake)");
            c.rumble = None;
            pads::tests::until("the pad second", || read(&mut c).len() > there.len());
            assert!(matches!(c.slots.first(), Some((Key::DualSense(_), _))));
            return;
        }
        pads::tests::until("the pad the player's", || {
            read(&mut c);
            c.slots.first().is_some_and(|(k, _)| k == Key::Pad(id))
        });
        let last = || stand_in::RUMBLED.lock().unwrap_or_else(|e| e.into_inner()).last().copied();
        c.hand().borrow_mut().motors = Motors { small: true, large: 20 };
        read(&mut c);
        let want = (23130, 2570); // (90 and 10 of 255, the owner's tuning)
        pads::tests::until("the motors", || last() == Some(want));
        c.front(false);
        pads::tests::until("still behind another program", || last() == Some((0, 0)));
        read(&mut c);
        assert!(c.rumble.as_ref().unwrap().sent.is_none(), "nothing sent behind another program");
        c.front(true);
        read(&mut c);
        pads::tests::until("the motors on return", || last() == Some(want));
        drop(c);
        assert_eq!(last(), Some((0, 0)), "still at the end");
    }

    /// Failed rumble is asked for anew after 1, 2, 4 ... seconds, at most 64, once for each failure (mac.rs's rule).
    #[test]
    fn a_failed_rumble_is_made_again() {
        let t0 = Instant::now();
        let s = Duration::from_secs;
        let mut r = Recovery::default();
        assert!(!r.due(t0) && r.failed(t0) && !r.due(t0 + Duration::from_millis(999)));
        assert!(r.due(t0 + s(1)) && !r.due(t0 + s(2)));
        let mut at = t0 + s(1);
        for wait in [2, 4, 8, 16, 32, 64, 64] {
            assert!(!r.failed(at) && !r.due(at + s(wait) - Duration::from_millis(1)) && r.due(at + s(wait)));
            at += s(wait);
        }
        assert!(r.worked() && !r.worked() && !r.due(at + s(100)));
    }
}
