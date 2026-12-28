// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! Every controller but the DualSense on Windows: Xbox and the pads made like it, DualShock 4, Switch Pro and the rest,
//! through SDL 3's gamepad part (the crate `gamepads`), on a thread of its own: a look for a new pad can take long, and
//! the game's loop never waits for one. Each pad is read 250 times a second, as a DualSense speaks; with none there, or
//! with another program in front, the thread sleeps and looks for a pad twice a second.
//!
//! Rumble is the plain motors, as on the Mac: the large one in the left handle, the small one in the right, at the
//! strengths `RumbleTuning` gives. One asked for lasts at most a minute there, so one that goes on is asked for again
//! every 25 seconds (as the Mac's).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use gamepads::{Axis, Button, Gamepad, Sdl};

use super::super::dualsense::{MAKER, PRODUCTS};
use super::super::{Snapshot, Strengths};
use super::wait::{self, Bell, Inside, Timer};

/// Between two readings of the pads there are; between two looks with none, or none wanted.
const READ: Duration = Duration::from_millis(4);
const REST: Duration = Duration::from_millis(500);
/// How often the list of pads is asked for while one is read (the pad that goes says so at once).
const LIST: Duration = Duration::from_millis(100);
/// A rumble's length as asked, and when one that goes on is asked for again.
const RUMBLE_MS: u32 = 60_000;
const RENEW: Duration = Duration::from_secs(25);

/// The newest reading of one pad: its number while it is connected, its inputs, when they last changed.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub id: u32,
    pub inputs: Snapshot,
    pub changed: Instant,
}

/// The motors asked for: on which pad, the large and the small.
type Rumble = (u32, u16, u16);

struct Shared {
    /// In the order they came.
    seen: Mutex<Vec<Seen>>,
    rumble: Mutex<Option<Rumble>>,
    in_front: AtomicBool,
    end: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The pads there are.
pub struct Pads {
    shared: Arc<Shared>,
    bell: Option<Bell>,
    thread: Option<std::thread::JoinHandle<()>>,
    ended: Option<std::sync::mpsc::Receiver<()>>,
}

/// How long the end waits for the motors to be still and SDL to be over: it may be in the middle of a look for new pads,
/// which Windows can take seconds over on a busy PC.
const END_WAIT: Duration = Duration::from_secs(1);

impl Pads {
    pub fn start() -> Pads {
        Pads::start_with(|_| {})
    }

    /// As `start`; `also` runs on the pads' thread once SDL is up (the checks' stand-in).
    fn start_with(also: impl FnOnce(&Sdl) + Send + 'static) -> Pads {
        let shared = Arc::new(Shared { seen: Mutex::default(), rumble: Mutex::default(), in_front: AtomicBool::new(true), end: AtomicBool::new(false) });
        let bell = Bell::new().ok();
        let (end, ended) = std::sync::mpsc::channel();
        let thread = bell.clone().and_then(|b| {
            let s = shared.clone();
            let run = move || {
                let _inside = Inside::begin();
                let from = Instant::now();
                // The DualSense is the game's own to read and write (dualsenses.rs, dualsense.rs): never SDL's.
                match Sdl::new(&PRODUCTS.map(|p| (MAKER, p))) {
                    Ok(sdl) => {
                        eprintln!("[controller] the gamepads' part is up after {:.0} ms", from.elapsed().as_secs_f64() * 1e3);
                        also(&sdl);
                        pass_on(&sdl, &s, &b);
                    }
                    Err(e) => eprintln!("[controller] controllers other than the DualSense cannot be read here: {e}"),
                }
                lock(&s.seen).clear();
                let _ = end.send(());
            };
            std::thread::Builder::new().name("gamepads".into()).spawn(run).ok()
        });
        Pads { shared, bell, thread, ended: Some(ended) }
    }

    fn ring(&self) {
        if let Some(b) = &self.bell {
            b.ring();
        }
    }

    /// Every pad's newest reading, in the order they came.
    pub fn seen(&self, into: &mut Vec<Seen>) {
        into.clear();
        into.extend_from_slice(&lock(&self.shared.seen));
    }

    /// The pad `id`'s motors from now on; none: every pad's still.
    pub fn play(&self, want: Option<(u32, Strengths)>) {
        let force = |v: f32| (v.clamp(0.0, 1.0) * 65535.0).round() as u16;
        let want = want.map(|(id, s)| (id, force(s.large), force(s.small)));
        if std::mem::replace(&mut *lock(&self.shared.rumble), want) != want {
            self.ring();
        }
    }

    /// Whether the game is in front (behind another program the pads are not read).
    pub fn front(&self, in_front: bool) {
        self.shared.in_front.store(in_front, Ordering::Release);
        self.ring();
    }
}

impl Drop for Pads {
    /// The motors still, SDL ended.
    fn drop(&mut self) {
        self.shared.end.store(true, Ordering::Release);
        self.ring();
        let ended = self.ended.take().is_some_and(|e| !matches!(e.recv_timeout(END_WAIT), Err(std::sync::mpsc::RecvTimeoutError::Timeout)));
        if ended && let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The pads read and rumbled until the end.
fn pass_on(sdl: &Sdl, shared: &Shared, bell: &Bell) {
    wait::on_time();
    let timer = Timer::new();
    let mut open: Vec<Gamepad<'_>> = Vec::new();
    let mut listed: Option<Instant> = None;
    // What plays, and since when.
    let mut plays: Option<(Rumble, Instant)> = None;
    while !shared.end.load(Ordering::Acquire) {
        sdl.update();
        let now = Instant::now();
        if listed.is_none_or(|at| now - at >= LIST) || open.iter().any(|p| !p.connected()) {
            listed = Some(now);
            open.retain(|p| {
                let there = p.connected();
                if !there {
                    eprintln!("[controller] {} went", p.name());
                }
                there
            });
            for id in sdl.ids() {
                if !open.iter().any(|p| p.id() == id)
                    && let Some(p) = sdl.open(id)
                {
                    let (maker, product) = p.made_by();
                    eprintln!("[controller] {} ({maker:04X}:{product:04X}): its buttons and sticks are the game's", p.name());
                    open.push(p);
                }
            }
        }
        {
            let mut seen = lock(&shared.seen);
            seen.retain(|s| open.iter().any(|p| p.id() == s.id));
            for p in &open {
                let inputs = inputs(p);
                match seen.iter_mut().find(|s| s.id == p.id()) {
                    Some(s) if s.inputs == inputs => {}
                    Some(s) => (s.inputs, s.changed) = (inputs, now),
                    None => seen.push(Seen { id: p.id(), inputs, changed: now }),
                }
            }
        }
        let want = *lock(&shared.rumble);
        let on = |id: u32| open.iter().find(|p| p.id() == id);
        if want != plays.map(|(r, _)| r) || plays.is_some_and(|(_, since)| now - since >= RENEW) {
            if let Some(((was, ..), _)) = plays
                && want.is_none_or(|(id, ..)| id != was)
                && let Some(p) = on(was)
            {
                p.rumble(0, 0, 0);
            }
            if let Some((id, large, small)) = want
                && let Some(p) = on(id)
            {
                p.rumble(large, small, RUMBLE_MS);
            }
            plays = want.map(|r| (r, now));
        }
        let idle = open.is_empty() || !shared.in_front.load(Ordering::Acquire);
        timer.wait(bell, if idle { REST } else { READ });
    }
    for p in &open {
        p.rumble(0, 0, 0);
    }
}

/// A pad's inputs as the game's names have them: each button by where it sits, the sticks up positive.
fn inputs(p: &Gamepad<'_>) -> Snapshot {
    let part = |a: Axis| (f32::from(p.axis(a)) / 32767.0).clamp(-1.0, 1.0);
    Snapshot {
        up: p.held(Button::Up),
        down: p.held(Button::Down),
        left: p.held(Button::Left),
        right: p.held(Button::Right),
        south: p.held(Button::South),
        east: p.held(Button::East),
        west: p.held(Button::West),
        north: p.held(Button::North),
        left_shoulder: p.held(Button::LeftShoulder),
        right_shoulder: p.held(Button::RightShoulder),
        left_trigger: part(Axis::LeftTrigger).max(0.0),
        right_trigger: part(Axis::RightTrigger).max(0.0),
        left_thumb: p.held(Button::LeftStick),
        right_thumb: p.held(Button::RightStick),
        menu: p.held(Button::Start),
        options: p.held(Button::Back),
        home: p.held(Button::Guide),
        touchpad: p.held(Button::Touchpad),
        left_stick: [part(Axis::LeftX), -part(Axis::LeftY)],
        right_stick: [part(Axis::RightX), -part(Axis::RightY)],
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use gamepads::stand_in;

    /// Only one check at a time runs SDL (it is one for the whole program).
    pub static ONE: Mutex<()> = Mutex::new(());

    /// The pads with a stand-in for an Xbox pad among them, its number told.
    pub fn with_a_stand_in() -> (Pads, u32) {
        let (tell, told) = std::sync::mpsc::channel();
        let pads = Pads::start_with(move |sdl| {
            let _ = tell.send(stand_in::connect(sdl, 0x045E, 0x0B12));
        });
        (pads, told.recv().expect("SDL").expect("a stand-in"))
    }

    pub fn until(what: &str, mut is: impl FnMut() -> bool) {
        let from = Instant::now();
        while !is() {
            assert!(from.elapsed() < Duration::from_secs(10), "never: {what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// A pad comes to the game, its motors play at the strengths asked and are still at the end.
    #[test]
    fn a_pad_comes_and_rumbles() {
        let _one = lock(&ONE);
        let (pads, id) = with_a_stand_in();
        let mut seen = Vec::new();
        until("the pad seen", || {
            pads.seen(&mut seen);
            seen.iter().any(|s| s.id == id)
        });
        lock(&stand_in::RUMBLED).clear();
        let last = || lock(&stand_in::RUMBLED).last().copied();
        pads.play(Some((id, Strengths { large: 1.0, small: 10.0 / 255.0 })));
        until("the motors", || last() == Some((65535, 2570)));
        pads.play(None);
        until("still", || last() == Some((0, 0)));
        pads.play(Some((id, Strengths { large: 0.5, small: 0.0 })));
        until("the motors again", || last() == Some((32768, 0)));
        drop(pads);
        assert_eq!(last(), Some((0, 0)), "still at the end");
    }
}
