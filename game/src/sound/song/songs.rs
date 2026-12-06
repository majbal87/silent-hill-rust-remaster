// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The songs and their state (U8a): a song opened from its record with the bank its channels play, played from its
//! start (paused or at once), stopped, closed; its volume; and the state the song reader keeps for each of its tracks.
//! The game's rules for them, kept: a song opens in the first song not open; playing sets every track at its start;
//! stopping ends the tracks and puts them back to their silent state; the volumes go back to 127.
//!
//! What this file does not do, being another unit's: the voices of a stopped song silenced and its channels reset
//! (the notes, U8b), a closed song's tones' envelopes put back (the banks, U8b and U8c), and how often the reader
//! ticks (U8b's tick).

use super::reader;
use crate::data::Song;

/// A song's status: closed, playing, stopped, ended (every track at its end), paused.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Closed,
    Playing,
    Stopped,
    Ended,
    Paused,
}

/// A song's loop, as its events ask at the end of the tick: go back to it, or save every track's place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoopRequest {
    #[default]
    None,
    Back,
    Mark,
}

/// A channel: the song whose channels it is, and its number there (0-15, as a song's events give it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Channel {
    pub song: usize,
    pub number: u8,
}

/// One of a song's tracks as it is read: where it is in the song's events, its loop, its tempo and timing, its last
/// note, the channel it plays on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Track {
    /// Where the next event is, in the song's events (its tracks one after another).
    pub position: u32,
    pub loop_point: u32,
    pub length: u32,
    /// The tempo's count, on by `tempo` each tick; each time it passes 255 the track's time moves on one step.
    pub tempo_count: u16,
    pub tempo: u16,
    /// What scaling the delta times left over, and its copy saved at the loop's start.
    pub time_fix: u16,
    pub time_fix_saved: u16,
    /// The steps to the next event, and its copy saved at the loop's start.
    pub delta: u16,
    pub delta_saved: u16,
    pub ended: bool,
    pub ended_saved: bool,
    /// How many times the loop goes back (127: for ever).
    pub loop_count: u8,
    /// The last note keyed on (the note a "last note off" keys off), and its copy saved at the loop's start.
    pub last_note: u8,
    pub last_note_saved: u8,
    pub channel: Channel,
}

impl Track {
    /// A track of song `song` as the game's sound start leaves it: nothing saved yet, and silenced.
    fn silent(song: usize) -> Track {
        let mut track = Track::default();
        track.silence(song);
        track
    }

    /// The track put in its silent state (as the game's sound start and a stop leave it): ended, at the start, no
    /// loop, tempo 114, no last note, on song `song`'s first channel. The copies saved at the loop's start are kept.
    fn silence(&mut self, song: usize) {
        self.ended = true;
        self.position = 0;
        self.loop_point = 0;
        self.loop_count = 0;
        self.delta = 0;
        self.length = 0;
        self.tempo_count = 114;
        self.tempo = 114;
        self.time_fix = 0;
        self.last_note = 0;
        self.channel = Channel { song, number: 0 };
    }
}

/// A song open: its events, the bank its channels play, whether it plays, its volumes, its tracks as they are read,
/// and the effects its own controls set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SongState {
    /// The song's tracks' events one after another, and each track's length.
    pub(super) events: Vec<u8>,
    pub(super) track_lengths: Vec<u32>,
    /// Ticks a beat.
    pub time_base: u16,
    /// The bank its channels play unless they pick one; -1 when the song is not open.
    pub bank: i32,
    pub status: Status,
    /// The song's volumes, 0-127 a side.
    pub left_volume: i16,
    pub right_volume: i16,
    /// The volume changed: its voices' volumes are sent again at the next tick.
    pub volume_changed: bool,
    /// The song's master volume, 0-127.
    pub master_volume: u16,
    /// The reverb fading in to `reverb_depth` (odd while it fades, 2 more each tick, the depth `<< 8` of it).
    pub reverb_fade: u16,
    pub reverb_depth: u16,
    /// The beat count (on the second track's steps) and its copy at the loop's start; the beat and control states
    /// as the song's control 118 sets them.
    pub beat: u32,
    pub beat_saved: i32,
    pub beat_status: u8,
    pub control_status: u8,
    pub(super) loop_request: LoopRequest,
    /// The tracks being read (`track_count` of them; the rest kept as the last song left them).
    pub tracks: Vec<Track>,
    pub track_count: usize,
    /// Each of the song's channels' last NRPN choice (control 99), which tells a data entry (control 6) whether it
    /// sets the loop count.
    pub(super) nrpn: [u8; 16],
    /// This song's own number.
    pub(super) number: usize,
}

impl SongState {
    /// Song `number` as the game's sound start leaves it: closed, volumes 127, its tracks silent.
    fn new(number: usize) -> SongState {
        SongState {
            events: Vec::new(),
            track_lengths: Vec::new(),
            time_base: 0,
            bank: -1,
            status: Status::Closed,
            left_volume: 127,
            right_volume: 127,
            volume_changed: false,
            master_volume: 127,
            reverb_fade: 0,
            reverb_depth: 0,
            beat: 0,
            beat_saved: 0,
            beat_status: 0,
            control_status: 0,
            loop_request: LoopRequest::None,
            tracks: Vec::new(),
            track_count: 0,
            nrpn: [0; 16],
            number,
        }
    }

    /// Track `tr`, there from now on (a track never read is in its silent state).
    pub(super) fn track(&mut self, tr: usize) -> &mut Track {
        if self.tracks.len() <= tr {
            let silent = Track::silent(self.number);
            self.tracks.resize(tr + 1, silent);
        }
        &mut self.tracks[tr]
    }

    /// The song's tracks put back to their silent state, its master volume 127 and no volume change or reverb fade:
    /// the song's part of silencing it (its voices and channels are the notes').
    pub fn silence_tracks(&mut self) {
        self.master_volume = 127;
        self.volume_changed = false;
        self.reverb_fade = 0;
        self.reverb_depth = 0;
        let song = self.number;
        for track in &mut self.tracks {
            track.silence(song);
        }
    }

    /// Ends each track, back at the start of the events.
    pub fn end_tracks(&mut self) {
        for tr in 0..self.track_count {
            let track = self.track(tr);
            track.ended = true;
            track.position = 0;
        }
    }

    /// Whether every track is at its end.
    pub fn all_ended(&self) -> bool {
        (0..self.track_count).all(|tr| self.tracks.get(tr).map_or(true, |t| t.ended))
    }
}

/// A song's event for the notes, read at a tick in the order the song gives them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SongEvent {
    /// The song read and its track.
    pub song: usize,
    pub track: usize,
    /// The channel it plays on.
    pub channel: Channel,
    what: What,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum What {
    NoteOn { note: u8, velocity: u8 },
    NoteOff { note: u8 },
    Control { control: u8, value: u8 },
    Bend { value: u8 },
    Program { program: u8 },
}

impl SongEvent {
    pub(super) fn new(song: usize, track: usize, channel: Channel, what: What) -> SongEvent {
        SongEvent { song, track, channel, what }
    }

    #[cfg(test)]
    pub(super) fn what(&self) -> What {
        self.what
    }

    /// A note keyed on: its note and velocity (1-127).
    pub fn note_on(&self) -> Option<(u8, u8)> {
        match self.what {
            What::NoteOn { note, velocity } => Some((note, velocity)),
            _ => None,
        }
    }

    /// A note keyed off: its note.
    pub fn note_off(&self) -> Option<u8> {
        match self.what {
            What::NoteOff { note } => Some(note),
            _ => None,
        }
    }

    /// A control: its number and value. The song's part of controls 118 (beat and control states) and 120, 121, 123
    /// (the song's tracks silenced) is done by the reader when it reads them; the notes do the rest.
    pub fn control(&self) -> Option<(u8, u8)> {
        match self.what {
            What::Control { control, value } => Some((control, value)),
            _ => None,
        }
    }

    /// A pitch bend: its value, 0-127, 64 none.
    pub fn bend(&self) -> Option<u8> {
        match self.what {
            What::Bend { value } => Some(value),
            _ => None,
        }
    }

    /// A program change: its program.
    pub fn program(&self) -> Option<u8> {
        match self.what {
            What::Program { program } => Some(program),
            _ => None,
        }
    }
}

/// The songs open, by number, and the events read and not yet played.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Songs {
    pub list: Vec<SongState>,
    /// The time base of the song last started: 0 leaves the delta times unscaled.
    pub(super) time_scale: i32,
    /// The events read, in order, for the notes to play (`take_events`).
    pub(super) events: Vec<SongEvent>,
}

impl Songs {
    /// Opens `song`, its channels playing bank `bank`, in the first song not open (a new one if every one is open),
    /// stopped; its number.
    pub fn open(&mut self, song: &Song, bank: i32) -> i32 {
        let n = match self.list.iter().position(|s| s.bank == -1) {
            Some(n) => n,
            None => {
                self.list.push(SongState::new(self.list.len()));
                self.list.len() - 1
            }
        };
        let s = &mut self.list[n];
        s.status = Status::Stopped;
        s.events = song.tracks.iter().flat_map(|t| t.events.iter().copied()).collect();
        s.track_lengths = song.tracks.iter().map(|t| t.events.len() as u32).collect();
        s.time_base = song.time_base as u16;
        s.bank = bank;
        n as i32
    }

    /// Song `song` (-1 or not open: nothing) from its start, each track at its first event; paused, or playing.
    pub fn play(&mut self, song: i32, paused: bool) {
        let Some(n) = self.open_song(song) else { return };
        reader::start_song(self, n);
        self.list[n].status = if paused { Status::Paused } else { Status::Playing };
    }

    /// Stops song `song` (-1 or not open: nothing): its tracks ended and put back to their silent state, its
    /// volumes back to 127. Its voices are silenced and its channels reset by the notes.
    pub fn stop(&mut self, song: i32) {
        let Some(n) = self.open_song(song) else { return };
        let s = &mut self.list[n];
        s.end_tracks();
        s.silence_tracks();
        s.right_volume = 127;
        s.left_volume = 127;
        s.status = Status::Stopped;
    }

    /// Closes song `song` (-1 or not open: nothing): its volumes back to 127; the bank it played, which the caller
    /// puts its tones' envelopes back for.
    pub fn close(&mut self, song: i32) -> Option<i32> {
        let n = self.open_song(song)?;
        let s = &mut self.list[n];
        let bank = s.bank;
        s.bank = -1;
        s.status = Status::Closed;
        s.right_volume = 127;
        s.left_volume = 127;
        Some(bank)
    }

    /// Sets song `song`'s volume, 0-127 a side; unless it is stopped, its voices' volumes are sent again at the next
    /// tick.
    pub fn set_volume(&mut self, song: i32, left: i16, right: i16) {
        let Ok(n) = usize::try_from(song) else { return };
        while self.list.len() <= n {
            self.list.push(SongState::new(self.list.len()));
        }
        let s = &mut self.list[n];
        s.left_volume = left & 0x7F;
        s.right_volume = right & 0x7F;
        if s.status != Status::Stopped {
            s.volume_changed = true;
        }
    }

    /// Song `song`'s status (a song never opened: closed).
    pub fn status(&self, song: i32) -> Status {
        usize::try_from(song).ok().and_then(|n| self.list.get(n)).map_or(Status::Closed, |s| s.status)
    }

    /// One tick of song `song`'s reading (its events due read into the events to play).
    pub fn read_tick(&mut self, song: usize) {
        reader::tick(self, song)
    }

    /// The events read since the last call, in order.
    pub fn take_events(&mut self) -> Vec<SongEvent> {
        std::mem::take(&mut self.events)
    }

    /// The song `song` if it is open.
    fn open_song(&self, song: i32) -> Option<usize> {
        let n = usize::try_from(song).ok()?;
        (self.list.get(n)?.bank != -1).then_some(n)
    }
}

/// Plays song `song` from its first event.
pub(super) fn start(w: &mut crate::World, song: i32) {
    w.songs.songs.play(song, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::SongTrack;

    fn a_song() -> Song {
        Song { time_base: 480, tracks: vec![SongTrack { events: vec![0, 0xFF, 0] }, SongTrack { events: vec![0, 0xFF, 0] }] }
    }

    /// The translation's open, play, stop, close and volume outcomes.
    #[test]
    fn open_play_stop_close() {
        let mut songs = Songs::default();
        assert_eq!(songs.open(&a_song(), 3), 0);
        assert_eq!(songs.open(&a_song(), 4), 1);
        assert_eq!(songs.status(0), Status::Stopped);
        songs.set_volume(0, 0x1FF, 40);
        assert_eq!((songs.list[0].left_volume, songs.list[0].right_volume, songs.list[0].volume_changed), (127, 40, false));
        songs.play(0, false);
        assert_eq!(songs.status(0), Status::Playing);
        // Track 1 starts after track 0's 3 bytes and has read its first delta time.
        assert_eq!(songs.list[0].tracks[1].position, 4);
        assert_eq!(songs.list[0].tracks[1].tempo, 104);
        songs.set_volume(0, 10, 20);
        assert!(songs.list[0].volume_changed);
        songs.play(1, true);
        assert_eq!(songs.status(1), Status::Paused);
        songs.stop(0);
        let s = &songs.list[0];
        assert_eq!((s.status, s.left_volume, s.right_volume, s.master_volume), (Status::Stopped, 127, 127, 127));
        assert_eq!(s.tracks[1], Track::silent(0));
        // A stop keeps the copies saved at the loop's start.
        songs.list[0].tracks[1].delta_saved = 7;
        songs.list[0].tracks[1].time_fix_saved = 9;
        songs.list[0].tracks[1].ended_saved = false;
        songs.list[0].tracks[1].last_note_saved = 60;
        songs.list[0].tracks[1].delta = 5;
        songs.list[0].tracks[1].last_note = 61;
        songs.stop(0);
        let t = songs.list[0].tracks[1];
        assert_eq!((t.delta_saved, t.time_fix_saved, t.ended_saved, t.last_note_saved), (7, 9, false, 60));
        assert_eq!((t.delta, t.last_note, t.ended, t.tempo), (0, 0, true, 114));
        assert_eq!(songs.close(0), Some(3));
        assert_eq!(songs.status(0), Status::Closed);
        assert_eq!(songs.close(0), None);
        songs.play(0, false);
        assert_eq!(songs.status(0), Status::Closed);
        // The first song not open is taken again.
        assert_eq!(songs.open(&a_song(), 5), 0);
        assert_eq!(songs.list[1].tracks[0].channel, Channel { song: 1, number: 0 });
    }
}
