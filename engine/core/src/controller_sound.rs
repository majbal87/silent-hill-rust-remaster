// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The sound the controller plays: the voices the game marks for it (`mixer::Mixer::on_controller`), mixed apart by
//! the sound's thread as the game mixes them (after each voice's volume, envelope and the master volume), handed to
//! the controller's player through `Feed`: a frame each output sample, its speaker (one channel) and what the grips
//! feel (left, right). Only the blocks where a marked voice sounds are handed over.
//!
//! The player takes it at its own pace (`Reader`): it starts once two hand-overs are in (and again after it ran dry),
//! and drops what is more than six hand-overs late down to three, so the controller never falls behind the screen. The
//! queue holds twelve at most. These counts are Version 1's rule for its controller's feed, where the game handed a
//! field's frames at a time (two fields: 1,470 of 44,100); here a hand-over is the sound device's block (`Feed::push`,
//! 512 frames at 48 kHz on the owner's Mac), so the controller plays the game's sound one block after the Mac does.
//!
//! What a step asks of the grips comes with its sound the same way (`Mark`): a sound's touch (`Effect`: its own shape
//! in the grips as it starts, `mixer::Mixer::touch`) and the sine each of the step's vibrations plays there (`Tone`,
//! `mixer::Mixer::tones`). The sound's thread notes each on the frame where it lands, among the frames it hands over, and
//! the player acts on it as it reaches that frame, so it is felt where the controller plays the step's sound. A block
//! with a mark is handed over (and the next one at least, so a player starts), as is every block while a touch plays or
//! a sine sounds.
//!
//! No block is lost on the way, and the sound's thread never waits: the player moves what came to its own queue at the
//! start of its block (`Feed::take`), and a block that finds it doing so goes with the next (`Feed`'s carry).

use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock, TryLockError};
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// One output sample for the controller: its speaker, and the grips' left and right.
pub type Frame = [f32; 3];

/// A sound's own touch in the grips each time it starts: its shape, strength (percent, up to 200), tone (0-100, as a
/// vibration's sharpness), length (ms) and each hand's share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effect {
    pub form: Form,
    pub strength: u16,
    pub tone: u16,
    pub length: u16,
    pub left: u16,
    pub right: u16,
}

/// An effect's shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Off,
    /// One short knock, fading at once.
    Tap,
    /// Two quick knocks, the second halfway.
    DoubleTap,
    /// Deep and soft climbing to sharper and stronger over its length, then a firm click (a reload).
    Rising,
    /// Strong at once, falling away softer and deeper (a swing).
    Falling,
    /// Even all through its length.
    Buzz,
}

/// A vibration's sine in the grips as a step leaves it (one it plays in the grips' actuators, `id` the app's number
/// for it): each grip's level (1 full, up to 2: past full scale the sine is clipped), its pitch (Hz) and its fade (s)
/// once the level falls.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tone {
    pub id: usize,
    pub level: [f32; 2],
    pub hz: f32,
    pub release: f32,
}

impl Tone {
    /// It sounds (a grip's level above 0).
    pub fn on(&self) -> bool {
        self.level != [0.0; 2]
    }
}

/// What a step asks of the grips from a frame of its sound: a sound's touch, or the sines of its vibrations from there
/// (one for each motor's at most; one left out falls silent with its own fade).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    Touch(Effect),
    Tones([Option<Tone>; 2]),
}

/// A Rising effect's click after its length, and the Falling's and the Buzz's rise (seconds).
const CLICK: f32 = 0.025;
const RAMP: f32 = 0.005;

impl Effect {
    pub const OFF: Effect = Effect { form: Form::Off, strength: 100, tone: 40, length: 200, left: 100, right: 100 };
    pub const LENGTH: (u16, u16) = (20, 1500);

    /// How long it plays (s): its length, and a Rising's click after it.
    pub fn seconds(&self) -> f32 {
        f32::from(self.length) / 1000.0 + if self.form == Form::Rising { CLICK } else { 0.0 }
    }

    /// Its level (1 full) and its pitch (a share of its tone's) `t` s in.
    pub fn at(&self, t: f32) -> (f32, f32) {
        let l = f32::from(self.length) / 1000.0;
        let x = (t / l).clamp(0.0, 1.0);
        match self.form {
            Form::Off => (0.0, 1.0),
            Form::Tap => ((-t / (l / 4.0)).exp(), 1.0),
            Form::DoubleTap => ((-(t % (l / 2.0)) / (l / 8.0)).exp(), 1.0),
            Form::Rising if t < l => (0.3 + 0.7 * x, 0.4 + 0.6 * x),
            Form::Rising => ((-(t - l) / (CLICK / 3.0)).exp(), 1.5),
            Form::Falling => ((t / RAMP).min(1.0) * (1.0 - x), 1.0 - 0.5 * x),
            Form::Buzz => ((t / RAMP).min((l - t) / RAMP).clamp(0.0, 1.0), 1.0),
        }
    }
}

/// The longest the queue holds, the most late a player plays, and where it drops to then, in hand-overs (Version 1:
/// 12, 6 and 3 of its fields).
const HELD: usize = 12;
const LATE: usize = 6;
const LATE_TO: usize = 3;
/// What a player waits for before it starts, in hand-overs (Version 1: two of its fields, "the game hands a field's at a
/// time"): it starts once more than one hand-over's frames are in (a block may be a frame longer than the last).
const PRIME: usize = 2;
/// How long after its last sound a channel still counts as sounding: what may wait in a player's queue (Version 1:
/// 7 of its fields).
const SOUNDING: Duration = Duration::from_millis(120);

/// The hand-over from the sound's thread to the controller's player. The sound's thread never waits for a player and
/// never throws a block away: a block that finds the player taking what came (`take`, a move of what waits) stays on
/// the sound's thread's side (`carry`) and goes with the next.
#[derive(Debug, Default)]
pub struct Feed {
    /// What came and no player took yet.
    inbox: Mutex<Queue>,
    /// What found the inbox busy: the sound's thread's own, handed over with its next block.
    carry: Mutex<Queue>,
    /// The frames' rate (0 before the first block).
    rate: AtomicU32,
    /// A hand-over's frames: the last block's (0 before the first).
    handover: AtomicUsize,
    /// When the speaker and the grips last had sound (nanoseconds since `born`, 0 never).
    last: [AtomicU64; 2],
    born: OnceLock<Instant>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Feed {
    /// A block of `frames` at `rate` (the sound's thread).
    pub fn push(&self, rate: u32, frames: &[Frame]) {
        self.push_with(rate, frames, &[]);
    }

    /// A block of `frames` at `rate` with the marks on its frames (each at its frame in the block), the sound's thread's:
    /// handed over unless a player is taking what came, then kept for the next block, never waiting and never lost.
    /// What waits is held to twelve hand-overs (no player takes it).
    pub fn push_with(&self, rate: u32, frames: &[Frame], marks: &[(usize, Mark)]) {
        self.rate.store(rate, Relaxed);
        self.handover.store(frames.len(), Relaxed);
        let mut carry = lock(&self.carry);
        let inbox = match self.inbox.try_lock() {
            Ok(q) => Some(q),
            Err(TryLockError::Poisoned(p)) => Some(p.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        };
        let mut q = match inbox {
            Some(mut q) => {
                q.append(&mut carry);
                drop(carry);
                q
            }
            None => carry,
        };
        q.extend(frames, marks);
        let over = q.len().saturating_sub(HELD * frames.len());
        q.drop_front(over);
        drop(q);
        let loud = |c: &[usize]| frames.iter().any(|f| c.iter().any(|&c| f[c].abs() >= 1.0 / 32_768.0));
        let now = self.since_born();
        if loud(&[0]) {
            self.last[0].store(now, Relaxed);
        }
        if loud(&[1, 2]) || !marks.is_empty() {
            self.last[1].store(now, Relaxed);
        }
    }

    fn since_born(&self) -> u64 {
        let b = *self.born.get_or_init(Instant::now);
        (b.elapsed().as_nanos() as u64).max(1)
    }

    /// The frames' rate (0: nothing came yet).
    pub fn rate(&self) -> u32 {
        self.rate.load(Relaxed)
    }

    /// A hand-over's frames (0: nothing came yet): what `Reader` counts in.
    pub fn handover(&self) -> usize {
        self.handover.load(Relaxed)
    }

    /// Whether the speaker and the grips had sound lately (it may still wait in a player's queue).
    pub fn sounding(&self) -> [bool; 2] {
        let now = self.since_born();
        self.last.each_ref().map(|l| {
            let at = l.load(Relaxed);
            at != 0 && now.saturating_sub(at) < SOUNDING.as_nanos() as u64
        })
    }

    /// What came since the last take, moved to the end of a player's own queue (`Reader::pop` takes from it): the
    /// hand-over held only for the move.
    pub fn take(&self, into: &mut Queue) {
        into.append(&mut lock(&self.inbox));
    }
}

/// What waits for a player: the frames handed over, and the marks on them.
#[derive(Debug, Default)]
pub struct Queue {
    frames: VecDeque<Frame>,
    /// The number of the front frame (the frames taken or dropped so far).
    front: u64,
    /// The marks waiting, each with the number of its frame.
    marks: VecDeque<(u64, Mark)>,
    /// The marks whose frame was taken, in order: the player acts on them (and empties this).
    pub started: Vec<Mark>,
}

impl Queue {
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// All of `other` moved to the end, its marks on the same frames.
    fn append(&mut self, other: &mut Queue) {
        let (first, from) = (self.front + self.frames.len() as u64, other.front);
        self.marks.extend(other.marks.drain(..).map(|(at, m)| (first + (at - from), m)));
        other.front += other.frames.len() as u64;
        self.frames.append(&mut other.frames);
    }

    fn extend(&mut self, frames: &[Frame], marks: &[(usize, Mark)]) {
        let first = self.front + self.frames.len() as u64;
        self.frames.extend(frames.iter().copied());
        self.marks.extend(marks.iter().map(|&(at, m)| (first + at as u64, m)));
    }

    /// The first `n` frames dropped, and the marks on them: a touch goes as the sound it came with goes; the last sines
    /// asked for among them are kept, on the new front frame, so a sine still ends where its step said.
    fn drop_front(&mut self, n: usize) {
        self.frames.drain(..n);
        self.front += n as u64;
        let mut tones = None;
        while let Some(&(_, m)) = self.marks.front().filter(|&&(at, _)| at < self.front) {
            if let Mark::Tones(t) = m {
                tones = Some(t);
            }
            self.marks.pop_front();
        }
        if let Some(t) = tones {
            self.marks.push_front((self.front, Mark::Tones(t)));
        }
    }

    /// The front frame taken, the marks on it started.
    fn pop_front(&mut self) -> Option<Frame> {
        let f = self.frames.pop_front()?;
        while let Some(&(at, m)) = self.marks.front()
            && at <= self.front
        {
            self.marks.pop_front();
            self.started.push(m);
        }
        self.front += 1;
        Some(f)
    }
}

/// A player's reading of the feed: silence until two hand-overs are in, again after it ran dry; what is more than six
/// late dropped to three.
#[derive(Debug, Default)]
pub struct Reader {
    primed: bool,
}

impl Reader {
    /// The next frame (silence while not primed), the marks on it put in `q.started`; `handover`:
    /// `Feed::handover`.
    pub fn pop(&mut self, q: &mut Queue, handover: usize) -> Frame {
        if !self.primed && q.len() > (PRIME - 1) * handover {
            self.primed = true;
        }
        if !self.primed {
            return [0.0; 3];
        }
        match q.pop_front() {
            Some(f) => f,
            None => {
                self.primed = false;
                [0.0; 3]
            }
        }
    }

    /// What is too late dropped (once a block).
    pub fn not_late(q: &mut Queue, handover: usize) {
        if q.len() > LATE * handover {
            let n = q.len() - LATE_TO * handover;
            q.drop_front(n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The feed: counted in hand-overs (the blocks it is handed): held to twelve; a player starts once two are in (one
    /// block after the first), drops what is more than six late to three, starts again after it ran dry; it says what
    /// sounded.
    #[test]
    fn the_feed() {
        let f = Feed::default();
        let mut q = Queue::default();
        f.take(&mut q);
        assert_eq!((f.rate(), f.handover(), f.sounding(), q.len()), (0, 0, [false; 2], 0));
        f.push(48_000, &[[0.0, 0.5, 0.0]; 512]);
        assert_eq!((f.rate(), f.handover(), f.sounding()), (48_000, 512, [false, true]));
        let mut r = Reader::default();
        f.take(&mut q);
        assert_eq!(r.pop(&mut q, f.handover()), [0.0; 3], "one hand-over in: not yet");
        f.push(48_000, &[[0.25, 0.0, 0.0]; 512]);
        assert_eq!(f.sounding(), [true, true]);
        f.take(&mut q);
        assert_eq!(r.pop(&mut q, f.handover()), [0.0, 0.5, 0.0], "two: it starts");
        for _ in 0..20 {
            f.push(48_000, &[[0.0; 3]; 512]);
        }
        let mut held = Queue::default();
        f.take(&mut held);
        assert_eq!(held.len(), 12 * 512, "held to twelve");
        Reader::not_late(&mut held, f.handover());
        assert_eq!(held.len(), 3 * 512, "late: down to three");
        Reader::not_late(&mut held, f.handover());
        assert_eq!(held.len(), 3 * 512, "three is not late");
        let mut q = Queue::default();
        assert_eq!(r.pop(&mut q, 512), [0.0; 3]);
        q.extend(&[[1.0; 3]; 512], &[]);
        assert_eq!(r.pop(&mut q, 512), [0.0; 3], "ran dry: two hand-overs again first");
        q.extend(&[[1.0; 3]; 512], &[]);
        assert_eq!(r.pop(&mut q, 512), [1.0; 3]);
    }

    /// A block that finds the player taking what came is not thrown away: it goes with the next, in its place, its
    /// marks on its frames.
    #[test]
    fn never_lost_on_the_way() {
        let tap = Mark::Touch(Effect { form: Form::Tap, strength: 30, tone: 7, length: 45, left: 100, right: 100 });
        let f = Feed::default();
        let busy = f.inbox.lock().unwrap();
        f.push_with(48_000, &[[0.0, 0.1, 0.0]; 512], &[(7, tap)]);
        f.push(48_000, &[[0.0, 0.2, 0.0]; 512]);
        drop(busy);
        f.push(48_000, &[[0.0, 0.3, 0.0]; 512]);
        let mut q = Queue::default();
        f.take(&mut q);
        assert_eq!(q.len(), 3 * 512);
        assert_eq!(q.marks, [(7, tap)]);
        let mut r = Reader::default();
        let got: Vec<f32> = (0..3 * 512).map(|_| r.pop(&mut q, 512)[1]).collect();
        assert_eq!([got[0], got[511], got[512], got[1023], got[1024], got[1535]], [0.1, 0.1, 0.2, 0.2, 0.3, 0.3], "in order");
        assert_eq!(q.started, [tap]);
        // Taken in two goes: the marks keep their frames.
        f.push_with(48_000, &[[0.0; 3]; 512], &[(3, tap)]);
        f.take(&mut q);
        f.push_with(48_000, &[[0.0; 3]; 512], &[(5, tap)]);
        f.take(&mut q);
        assert_eq!(q.marks, [(3 * 512 + 3, tap), (4 * 512 + 5, tap)]);
    }

    /// A touch handed over with the sound: started as the player takes its frame (the player starting at two
    /// hand-overs, as for the sound); one on a frame dropped (late, or more than the queue holds) goes with it.
    #[test]
    fn touches_with_the_sound() {
        let e = Effect { form: Form::Tap, strength: 30, tone: 7, length: 45, left: 100, right: 100 };
        let tap = Mark::Touch(e);
        let f = Feed::default();
        f.push_with(48_000, &[[0.0; 3]; 512], &[(100, tap)]);
        assert_eq!(f.sounding(), [false, true], "the grips play");
        let mut r = Reader::default();
        let mut q = Queue::default();
        f.take(&mut q);
        r.pop(&mut q, 512);
        assert!(q.started.is_empty(), "one hand-over in: not yet");
        f.push(48_000, &[[0.0; 3]; 512]);
        f.take(&mut q);
        for n in 0..100 {
            r.pop(&mut q, 512);
            assert!(q.started.is_empty(), "frame {n}");
        }
        r.pop(&mut q, 512);
        assert_eq!(q.started, vec![tap], "on its frame");
        q.started.clear();
        for _ in 0..8 {
            f.push_with(48_000, &[[0.0; 3]; 512], &[(0, tap)]);
        }
        f.take(&mut q);
        Reader::not_late(&mut q, 512);
        r.pop(&mut q, 512);
        assert_eq!(q.started.len(), 1, "the touches of the frames dropped as late went with them: the next one's");
        q.started.clear();
        for _ in 0..20 {
            f.push_with(48_000, &[[0.0; 3]; 512], &[(0, tap)]);
        }
        let mut q = Queue::default();
        f.take(&mut q);
        assert_eq!(q.marks.len(), 12, "no player: held as the frames are");
        Reader::not_late(&mut q, 512);
        assert_eq!(q.marks.len(), 3);
    }

    /// The sines a step asks for: on its frame, as a touch; those on frames dropped are kept on the new front frame (the
    /// last of them), so a sine that stopped there still stops.
    #[test]
    fn the_sines_with_the_sound() {
        let shot = Tone { id: 1, level: [1.0, 0.5], hz: 41.0, release: 0.138 };
        let (on, off) = (Mark::Tones([None, Some(shot)]), Mark::Tones([None; 2]));
        let f = Feed::default();
        for (k, m) in [on, off, on, off].into_iter().enumerate() {
            f.push_with(48_000, &[[0.0; 3]; 512], &[(k * 10, m)]);
        }
        let mut q = Queue::default();
        f.take(&mut q);
        q.drop_front(1_000);
        assert_eq!(q.marks, [(1_000, off), (1_044, on), (1_566, off)], "the last of the dropped kept: the sine stopped");
        let mut r = Reader::default();
        r.pop(&mut q, 512);
        assert_eq!(q.started, [off]);
        assert!(shot.on() && !Tone { level: [0.0; 2], ..shot }.on());
    }
}
