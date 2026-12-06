// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! A song's events read (U8a): a song set up to play from its start, and at each of the song player's ticks each
//! playing track's tempo counted on and, when its next event is due, its events read in order for the notes to play,
//! with the song's loop. The game's songs are Konami's own format (KDT), kept as their events: a byte below 0x80 is
//! a note (then its velocity, 0 a key off), else a command; each event's last byte with bit 7 set means another
//! follows at once, else a delta time (7 bits a byte) does.
//!
//! The song's own state changes are made here as the events are read, in their order: the loop's mark and its way
//! back, the tempo, the channel, the loop count (a data entry after NRPN 20), and the song's part of controls 30
//! (its master volume), 118 (its beat and control states) and 120, 121, 123 (its tracks silenced). Everything the
//! notes do with an event is theirs (U8b), from `Songs::take_events`.

use super::songs::{Channel, LoopRequest, SongEvent, SongState, Songs, Status, What};

/// The KDT commands (the byte without bit 7): the next byte the channel, the tempo, the pitch bend, the program;
/// the last note keyed off, with another event at once or not; the track's end. Any other is a control, the next
/// byte its value.
const SET_CHANNEL: u8 = 0x46;
const SET_TEMPO: u8 = 0x47;
const SET_BEND: u8 = 0x48;
const SET_PROGRAM: u8 = 0x49;
const LAST_NOTE_OFF: u8 = 0x4A;
const LAST_NOTE_OFF_MORE: u8 = 0x4B;
const END: u8 = 0x7F;

/// The control that marks the song's loop (NRPN MSB) and its values: the loop's start, the loop back; a data entry
/// after NRPN 20 sets the loop count.
const LOOP_CONTROL: u8 = 99;
const LOOP_START: u8 = 20;
const LOOP_END: u8 = 30;
const DATA_ENTRY: u8 = 6;

/// The controls whose song part the reader does: the master volume, the beat and control states, silencing.
const MASTER_VOLUME: u8 = 30;
const BEAT: u8 = 118;
const SILENCE: [u8; 3] = [120, 121, 123];

/// Every track's tempo when a song starts.
const START_TEMPO: u16 = 104;

/// The track whose steps count the beats: the format's number, 1 for a song of several tracks.
const BEAT_TRACK: usize = 1;

/// The next byte of track `tr`'s events, or `u32::MAX` (the track ended) past the song's events.
fn next_byte(s: &mut SongState, tr: usize) -> u32 {
    let at = s.tracks[tr].position;
    let byte = s.events.get(at as usize).copied().unwrap_or(0) as u32;
    s.tracks[tr].position = at.wrapping_add(1);
    if (s.events.len() as u32) < s.tracks[tr].position {
        s.tracks[tr].ended = true;
        return u32::MAX;
    }
    byte
}

/// A delta time from track `tr`'s events (7 bits a byte, bit 7 set on all but the last); 0 when the track ended.
/// A track that ends inside the number stops there with 0 (the original read on for ever: a hang fixed, which no
/// song on the disc reaches).
fn read_number(s: &mut SongState, tr: usize) -> u32 {
    let mut c = next_byte(s, tr) as i32;
    if c == 0 {
        return 0;
    }
    if c == -1 {
        s.tracks[tr].ended = true;
        return 0;
    }
    let mut value = c;
    if c & 0x80 != 0 {
        value = c & 0x7F;
        loop {
            c = next_byte(s, tr) as i32;
            if c == -1 {
                return 0;
            }
            value = value.wrapping_shl(7).wrapping_add(c & 0x7F);
            if c & 0x80 == 0 {
                break;
            }
        }
    }
    value as u32
}

/// Scales track `tr`'s delta time from the song's time base to the player's ticks, the remainder carried in its
/// timing correction (time bases 288 and 360 drop it).
fn scale_delta(s: &mut SongState, tr: usize) {
    let division = s.time_base;
    let t = &mut s.tracks[tr];
    let mut carry = |times: u16, mask: u16, divisor: u16| {
        if times != 1 {
            t.delta = t.delta.wrapping_mul(times);
        }
        t.delta = t.delta.wrapping_add(t.time_fix);
        t.time_fix = t.delta & mask;
        t.delta /= divisor;
    };
    match division {
        48 => carry(10, 3, 4),
        96 => carry(5, 3, 4),
        192 | 240 => carry(1, 1, 2),
        288 | 360 => t.delta /= 3,
        480 | 384 => carry(1, 3, 4),
        768 | 960 => carry(1, 7, 8),
        _ => {}
    }
}

/// Sets song `n` up to play from its start: its loop and beat state cleared, the time scale its time base, then
/// each track at its start one after another, tempo 104, its loop there, its first delta time read and scaled.
pub(super) fn start_song(songs: &mut Songs, n: usize) {
    let s = &mut songs.list[n];
    s.loop_request = LoopRequest::None;
    s.beat = 0;
    s.beat_status = 0x10;
    s.control_status = 0;
    s.beat_saved = 0;
    s.track_count = s.track_lengths.len();
    songs.time_scale = s.time_base as i32;
    let mut at = 0u32;
    for tr in 0..s.track_count {
        let length = s.track_lengths[tr];
        let t = s.track(tr);
        t.position = at;
        t.length = length;
        at = at.wrapping_add(length);
        t.tempo = START_TEMPO;
        t.tempo_count = START_TEMPO;
        t.loop_point = t.position;
        s.tracks[tr].delta = read_number(s, tr) as u16;
        let t = &mut s.tracks[tr];
        t.ended = false;
        t.last_note = 0;
        t.time_fix = 0;
        if songs.time_scale != 0 {
            scale_delta(s, tr);
        }
    }
}

/// One tick of song `n` (not playing, or no such song: nothing): each track not ended counts its tempo on, and
/// each time it passes 255 the beat counts on (on the beat track) and the delta time counts down; at 0 its events
/// due are read and the next delta time read. The song's loop its events asked is then done for every track.
///
/// The original's tick reads every song in their order; a caller does the same by calling this for each song in
/// order, once a tick.
pub(super) fn tick(songs: &mut Songs, n: usize) {
    let Some(s) = songs.list.get(n) else { return };
    if s.status != Status::Playing {
        return;
    }
    let mut tr = 0;
    while tr < songs.list[n].track_count {
        if !songs.list[n].tracks[tr].ended {
            count_on(songs, n, tr);
        }
        tr += 1;
    }
    if songs.list[n].loop_request != LoopRequest::None {
        do_loop(&mut songs.list[n]);
    }
}

/// One tick of track `tr` of song `n`: its tempo counted on, and past 255 its delta time counted down or its events
/// due read.
fn count_on(songs: &mut Songs, n: usize, tr: usize) {
    let s = &mut songs.list[n];
    let t = &mut s.tracks[tr];
    t.tempo_count = t.tempo_count.wrapping_add(t.tempo);
    if t.tempo_count <= 0xFF {
        return;
    }
    t.tempo_count &= 0xFF;
    if tr == BEAT_TRACK {
        s.beat = s.beat.wrapping_add(1);
    }
    let t = &mut s.tracks[tr];
    if t.delta != 0 {
        t.delta -= 1;
        return;
    }
    loop {
        let more = read_event(songs, n, tr);
        let time_scale = songs.time_scale;
        let s = &mut songs.list[n];
        if !s.tracks[tr].ended {
            if !more {
                s.tracks[tr].delta = read_number(s, tr) as u16;
            }
            if s.tracks[tr].delta != 0 && time_scale != 0 {
                scale_delta(s, tr);
            }
            if s.tracks[tr].delta == 0 {
                continue;
            }
        }
        let t = &mut s.tracks[tr];
        if t.delta != 0 {
            t.delta -= 1;
        }
        break;
    }
}

/// Reads track `tr`'s next event of song `n`: a note (keyed on, or off at velocity 0; it becomes the track's last
/// note) or a command. Whether another event follows at once (bit 7 of its last byte).
fn read_event(songs: &mut Songs, n: usize, tr: usize) -> bool {
    let s = &mut songs.list[n];
    let c = next_byte(s, tr) as u8;
    let value: u8;
    let channel = s.tracks[tr].channel;
    if c & 0x80 == 0 {
        value = next_byte(s, tr) as u8;
        let note = c & 0x7F;
        let what = if value & 0x7F != 0 {
            What::NoteOn { note, velocity: value & 0x7F }
        } else {
            What::NoteOff { note }
        };
        s.tracks[tr].last_note = c;
        songs.events.push(SongEvent::new(n, tr, channel, what));
    } else {
        match c & 0x7F {
            LAST_NOTE_OFF | LAST_NOTE_OFF_MORE => {
                let note = s.tracks[tr].last_note;
                songs.events.push(SongEvent::new(n, tr, channel, What::NoteOff { note }));
                return c & 0x7F == LAST_NOTE_OFF_MORE;
            }
            SET_TEMPO => {
                value = next_byte(s, tr) as u8;
                let tempo = (value & 0x7F) as u16 * 2 + 2;
                let count = s.track_count;
                // The tempo goes to the song of the track's channel, as many tracks as the song read has.
                if let Some(target) = songs.list.get_mut(channel.song) {
                    for t in 0..count {
                        target.track(t).tempo = tempo;
                    }
                }
            }
            SET_BEND => {
                value = next_byte(s, tr) as u8;
                songs.events.push(SongEvent::new(n, tr, channel, What::Bend { value: value & 0x7F }));
            }
            SET_PROGRAM => {
                value = next_byte(s, tr) as u8;
                songs.events.push(SongEvent::new(n, tr, channel, What::Program { program: value & 0x7F }));
            }
            SET_CHANNEL => {
                value = next_byte(s, tr) as u8;
                s.tracks[tr].channel = Channel { song: n, number: value & 0xF };
            }
            END => {
                value = next_byte(s, tr) as u8;
                s.tracks[tr].ended = true;
            }
            control => {
                value = next_byte(s, tr) as u8;
                // A control plays on the song read's channel of the track's channel number.
                let on = Channel { song: n, number: channel.number };
                control_event(songs, n, tr, on, control, value & 0x7F);
            }
        }
    }
    value & 0x80 != 0
}

/// A control `control` of value `value` on `channel`, read from track `tr` of song `n`: control 99 marks the song's
/// loop (20 its start, 30 back to it, done at the end of the tick); a data entry after NRPN 20 sets every track's
/// loop count; then the song's part of the control, and the control for the notes.
fn control_event(songs: &mut Songs, n: usize, tr: usize, channel: Channel, control: u8, value: u8) {
    let s = &mut songs.list[n];
    if control == LOOP_CONTROL {
        if value == LOOP_START {
            s.loop_request = LoopRequest::Mark;
        } else if value == LOOP_END {
            s.loop_request = LoopRequest::Back;
        }
    }
    let number = (channel.number & 0xF) as usize;
    if control == DATA_ENTRY && s.nrpn[number] == LOOP_START {
        for t in 0..s.track_count {
            s.track(t).loop_count = value;
        }
    }
    match control {
        LOOP_CONTROL => s.nrpn[number] = value,
        MASTER_VOLUME => s.master_volume = value as u16,
        BEAT => {
            if value >= 64 {
                s.control_status = value;
            } else if value <= 32 {
                s.beat = 0;
                s.beat_status = value;
            } else {
                s.beat_status = value - 33;
            }
        }
        c if SILENCE.contains(&c) => s.silence_tracks(),
        _ => {}
    }
    songs.events.push(SongEvent::new(n, tr, channel, What::Control { control, value }));
}

/// The song's loop as its events asked: the mark saves every track's place (loop count 127: for ever) and the beat
/// count; the way back puts back each track whose loop count has not run out (counting it down below 127) and the
/// beat count. The request is cleared.
fn do_loop(s: &mut SongState) {
    let request = s.loop_request;
    for tr in 0..s.track_count {
        let t = s.track(tr);
        if request == LoopRequest::Mark {
            t.loop_count = 127;
            t.loop_point = t.position;
            t.delta_saved = t.delta;
            t.time_fix_saved = t.time_fix;
            t.ended_saved = t.ended;
            t.last_note_saved = t.last_note;
        } else if request == LoopRequest::Back && t.loop_count != 0 {
            if t.loop_count < 127 {
                t.loop_count -= 1;
            }
            t.position = t.loop_point;
            t.delta = t.delta_saved;
            t.time_fix = t.time_fix_saved;
            t.ended = t.ended_saved;
            t.last_note = t.last_note_saved;
        }
    }
    if request == LoopRequest::Mark {
        s.beat_saved = s.beat as i32;
    } else if request == LoopRequest::Back {
        s.beat = s.beat_saved as u32;
    }
    s.loop_request = LoopRequest::None;
}

/// Reads song `song`'s events due at its next tick.
pub(super) fn read_tick(w: &mut crate::World, song: usize) {
    tick(&mut w.songs.songs, song)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Song, SongTrack};

    /// An event as the translation plays it: its channel number (the song's 16 channels from song x 16), its kind
    /// (0x90 key on, 0x80 key off, 0xB0 control, 0xE0 bend, 0xC0 program) and its two values.
    type Played = (u8, u8, u8, u8);

    /// The translation's KDT reading (audio/seq/reader.rs and songs.rs `play`, with notes.rs `silence_all` and
    /// `silence_song`'s track part and controls.rs's song part of controls 30, 99, 118, 120, 121, 123), written out
    /// as it reads: over the KDT file's bytes from its start, two songs of 32 tracks, the song read and the time
    /// scale shared. The reference the reader is checked against.
    mod translation {
        use super::Played;

        #[derive(Clone, Copy, Default)]
        pub struct Track {
            pub position: u32,
            pub loop_point: u32,
            pub length: u32,
            pub tempo: u16,
            pub tempo2: u16,
            pub time_fix: u16,
            pub time_fix_saved: u16,
            pub delta: u16,
            pub delta_saved: u16,
            pub ended: u8,
            pub ended_saved: u8,
            pub loop_count: u8,
            pub status: u8,
            pub status_saved: u8,
            pub channel: u8,
        }

        #[derive(Clone, Default)]
        pub struct Song {
            pub tracks: [Track; 32],
            pub data: Vec<u8>,
            pub status: i16,
            pub data_size: i32,
            pub beat: u32,
            pub beat_saved: i32,
            pub format: u16,
            pub track_count: u16,
            pub division: u16,
            pub loop_request: u8,
            pub beat_status: u8,
            pub control_status: u8,
            pub master_volume: u16,
        }

        #[derive(Default)]
        pub struct Seq {
            pub songs: [Song; 2],
            pub nrpn_msb: [u8; 32],
            pub current_song: i32,
            pub time_scale: i32,
            pub played: Vec<Played>,
        }

        const PLAYING: i16 = 1;
        const LOOP_BACK: u8 = 1;
        const LOOP_MARK: u8 = 2;

        impl Seq {
            /// The driver started: both songs silenced.
            pub fn new() -> Seq {
                let mut seq = Seq::default();
                seq.silence_song(0);
                seq.silence_song(1);
                seq
            }

            pub fn silence_song(&mut self, song_no: i32) {
                let song = &mut self.songs[song_no as usize];
                song.master_volume = 127;
                for track in &mut song.tracks {
                    track.ended = 1;
                    track.position = 0;
                    track.loop_point = 0;
                    track.loop_count = 0;
                    track.delta = 0;
                    track.length = 0;
                    track.tempo = 114;
                    track.tempo2 = 114;
                    track.time_fix = 0;
                    track.status = 0;
                    track.channel = (song_no * 16) as u8;
                }
            }

            /// `play` (mode 1) of the KDT file `data` in song `song`.
            pub fn play(&mut self, song: usize, data: Vec<u8>) {
                self.songs[song].data = data;
                self.songs[song].data_size = 0x10000;
                self.start_song(song as i32);
                self.songs[song].status = PLAYING;
            }

            fn cur(&mut self) -> &mut Song {
                &mut self.songs[self.current_song as usize]
            }

            fn next_byte(&mut self, tr: usize) -> u32 {
                let song = self.cur();
                let p = song.tracks[tr].position;
                let byte = song.data.get(p as usize).copied().unwrap_or(0) as u32;
                song.tracks[tr].position = p.wrapping_add(1);
                if (song.data_size as u32) < song.tracks[tr].position {
                    song.tracks[tr].ended = 1;
                    return u32::MAX;
                }
                byte
            }

            fn read_number(&mut self, tr: usize) -> u32 {
                let mut c = self.next_byte(tr) as i32;
                if c == 0 {
                    return 0;
                }
                if c == -1 {
                    self.cur().tracks[tr].ended = 1;
                    return 0;
                }
                let mut value = c;
                if c & 0x80 != 0 {
                    value = c & 0x7F;
                    loop {
                        c = self.next_byte(tr) as i32;
                        if c == -1 {
                            return 0; // the original reads on for ever
                        }
                        value = value.wrapping_shl(7).wrapping_add(c & 0x7F);
                        if c & 0x80 == 0 {
                            break;
                        }
                    }
                }
                value as u32
            }

            fn word(&self, song: usize, at: usize) -> u32 {
                let d = &self.songs[song].data;
                u32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])
            }

            fn read_header(&mut self, song: i32) {
                self.current_song = song;
                let n = song as usize;
                let (time_base, tracks, size) = (self.word(n, 8), self.word(n, 12), self.word(n, 4));
                let s = &mut self.songs[n];
                s.loop_request = 0;
                s.beat = 0;
                s.beat_status = 0x10;
                s.control_status = 0;
                s.beat_saved = 0;
                s.division = time_base as u16;
                s.track_count = tracks as u16;
                if s.track_count > 32 {
                    s.track_count = 32;
                }
                s.data_size = size as i32;
                s.format = 1;
                self.time_scale = s.division as i32;
            }

            fn scale_delta(&mut self, tr: usize) {
                let division = self.cur().division;
                let t = &mut self.cur().tracks[tr];
                let mut carry = |times: u16, mask: u16, divisor: u16| {
                    if times != 1 {
                        t.delta = t.delta.wrapping_mul(times);
                    }
                    t.delta = t.delta.wrapping_add(t.time_fix);
                    t.time_fix = t.delta & mask;
                    t.delta /= divisor;
                };
                match division {
                    48 => carry(10, 3, 4),
                    96 => carry(5, 3, 4),
                    192 | 240 => carry(1, 1, 2),
                    288 | 360 => t.delta /= 3,
                    480 | 384 => carry(1, 3, 4),
                    768 | 960 => carry(1, 7, 8),
                    _ => {}
                }
            }

            fn start_song(&mut self, song: i32) {
                self.time_scale = 0;
                self.current_song = song;
                self.read_header(song);
                let n = song as usize;
                let version = self.songs[n].data[3];
                let mut at = if version == b'1' { self.songs[n].track_count as u32 * 2 + 0x10 } else { 0x50 };
                for tr in 0..self.songs[n].track_count as usize {
                    let size = u16::from_le_bytes([self.songs[n].data[16 + tr * 2], self.songs[n].data[17 + tr * 2]]);
                    let t = &mut self.songs[n].tracks[tr];
                    t.position = at;
                    t.length = size as u32;
                    at = at.wrapping_add(t.length);
                    t.tempo2 = 104;
                    t.tempo = 104;
                    t.loop_point = t.position;
                    let delta = self.read_number(tr) as u16;
                    let t = &mut self.songs[n].tracks[tr];
                    t.delta = delta;
                    t.ended = 0;
                    t.status = 0;
                    t.time_fix = 0;
                    if self.time_scale != 0 {
                        self.scale_delta(tr);
                    }
                }
            }

            fn control(&mut self, chan: u8, control: u8, value: u8) {
                let song_no = chan as usize >> 4;
                match control {
                    30 => self.songs[song_no].master_volume = value as u16,
                    99 => self.nrpn_msb[chan as usize] = value,
                    118 => {
                        let song = &mut self.songs[song_no];
                        if value >= 64 {
                            song.control_status = value;
                        } else if value <= 32 {
                            song.beat = 0;
                            song.beat_status = value;
                        } else {
                            song.beat_status = value - 33;
                        }
                    }
                    120 | 121 | 123 => self.silence_song(chan as i32 >> 4),
                    _ => {}
                }
                self.played.push((chan, 0xB0, control, value));
            }

            fn channel_event(&mut self, status: u8, c1: u8, c2: u8) {
                let chan = (status & 0xF) | (self.current_song as u8).wrapping_mul(0x10);
                if c1 == 99 {
                    if c2 == 20 {
                        self.cur().loop_request = LOOP_MARK;
                    } else if c2 == 30 {
                        self.cur().loop_request = LOOP_BACK;
                    }
                }
                if c1 == 6 && self.nrpn_msb[chan as usize] == 20 {
                    for tr in 0..self.cur().track_count as usize {
                        self.cur().tracks[tr].loop_count = c2;
                    }
                }
                self.control(chan, c1, c2);
            }

            fn kdt_event(&mut self, tr: usize) -> u8 {
                let c = self.next_byte(tr) as u8;
                let value: u8;
                let chan = self.cur().tracks[tr].channel;
                if c & 0x80 == 0 {
                    value = self.next_byte(tr) as u8;
                    if value & 0x7F != 0 {
                        self.played.push((chan, 0x90, c & 0x7F, value & 0x7F));
                    } else {
                        self.played.push((chan, 0x80, c & 0x7F, 0));
                    }
                    self.cur().tracks[tr].status = c;
                } else {
                    match c & 0x7F {
                        0x4A | 0x4B => {
                            let note = self.cur().tracks[tr].status;
                            self.played.push((chan, 0x80, note, 0));
                            return (c & 0x7F == 0x4B) as u8;
                        }
                        0x47 => {
                            value = self.next_byte(tr) as u8;
                            for t in 0..self.cur().track_count as usize {
                                let tempo = (value & 0x7F) as u16 * 2 + 2;
                                self.songs[(chan >> 4) as usize].tracks[t].tempo2 = tempo;
                            }
                        }
                        0x48 => {
                            value = self.next_byte(tr) as u8;
                            self.played.push((chan, 0xE0, 0, value & 0x7F));
                        }
                        0x49 => {
                            value = self.next_byte(tr) as u8;
                            self.played.push((chan, 0xC0, value & 0x7F, 0));
                        }
                        0x46 => {
                            value = self.next_byte(tr) as u8;
                            self.cur().tracks[tr].channel =
                                (value & 0xF).wrapping_add((self.current_song as u8).wrapping_mul(0x10));
                        }
                        0x7F => {
                            value = self.next_byte(tr) as u8;
                            self.cur().tracks[tr].ended = 1;
                        }
                        control => {
                            value = self.next_byte(tr) as u8;
                            self.channel_event((chan & 0xF) | 0xB0, control, value & 0x7F);
                        }
                    }
                }
                (value & 0x80 != 0) as u8
            }

            /// `midi_smf_main`: one tick of both songs.
            pub fn read_songs(&mut self) {
                let kept = self.current_song;
                self.current_song = 0;
                while self.current_song < 2 {
                    if self.cur().status == PLAYING {
                        let mut tr = 0;
                        while tr < self.cur().track_count as usize {
                            if self.cur().tracks[tr].ended == 0 {
                                self.count_on(tr);
                            }
                            tr += 1;
                        }
                        if self.cur().loop_request != 0 {
                            self.do_loop();
                        }
                    }
                    self.current_song += 1;
                }
                self.current_song = kept;
            }

            fn count_on(&mut self, tr: usize) {
                let s = self.cur();
                let t = &mut s.tracks[tr];
                t.tempo = t.tempo.wrapping_add(t.tempo2);
                if t.tempo <= 0xFF {
                    return;
                }
                t.tempo &= 0xFF;
                if tr == s.format as usize {
                    s.beat = s.beat.wrapping_add(1);
                }
                if s.tracks[tr].delta != 0 {
                    s.tracks[tr].delta -= 1;
                    return;
                }
                loop {
                    let more = self.kdt_event(tr) != 0;
                    if self.cur().tracks[tr].ended == 0 {
                        if !more {
                            let delta = self.read_number(tr) as u16;
                            self.cur().tracks[tr].delta = delta;
                        }
                        if self.cur().tracks[tr].delta != 0 && self.time_scale != 0 {
                            self.scale_delta(tr);
                        }
                        if self.cur().tracks[tr].delta == 0 {
                            continue;
                        }
                    }
                    if self.cur().tracks[tr].delta != 0 {
                        self.cur().tracks[tr].delta -= 1;
                    }
                    break;
                }
            }

            fn do_loop(&mut self) {
                let s = self.cur();
                for tr in 0..s.track_count as usize {
                    let request = s.loop_request;
                    let t = &mut s.tracks[tr];
                    if request == LOOP_MARK {
                        t.loop_count = 127;
                        t.loop_point = t.position;
                        t.delta_saved = t.delta;
                        t.time_fix_saved = t.time_fix;
                        t.ended_saved = t.ended;
                        t.status_saved = t.status;
                    } else if request == LOOP_BACK && t.loop_count != 0 {
                        if t.loop_count < 127 {
                            t.loop_count -= 1;
                        }
                        t.position = t.loop_point;
                        t.delta = t.delta_saved;
                        t.time_fix = t.time_fix_saved;
                        t.ended = t.ended_saved;
                        t.status = t.status_saved;
                    }
                }
                if s.loop_request == LOOP_MARK {
                    s.beat_saved = s.beat as i32;
                } else if s.loop_request == LOOP_BACK {
                    s.beat = s.beat_saved as u32;
                }
                s.loop_request = 0;
            }
        }
    }

    /// The player's songs, read in place from the game's data file `SILENT` (`SH_FILES`, else `rom/` in a folder above
    /// this crate; never copied): each KDT song where one starts at a 2048-byte boundary, its bytes as long as its
    /// header says.
    fn disc_songs() -> Vec<Vec<u8>> {
        let path = std::env::var_os("SH_FILES").map(std::path::PathBuf::from).or_else(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().map(|a| a.join("rom")).find(|p| p.join("SILENT").exists())
        });
        let path = path.expect("the player's extracted files: set SH_FILES or keep them in a rom/ folder above the project");
        let data = std::fs::read(path.join("SILENT")).expect("the game's data file reads");
        let mut songs = Vec::new();
        for at in (0..data.len().saturating_sub(16)).step_by(2048) {
            if &data[at..at + 4] == b"KDT1" || &data[at..at + 4] == b"KDT " {
                let size = u32::from_le_bytes([data[at + 4], data[at + 5], data[at + 6], data[at + 7]]) as usize;
                songs.push(data[at..at + size].to_vec());
            }
        }
        songs
    }

    /// Our song record from a KDT file (as the converter makes it).
    fn record(kdt: &[u8]) -> Song {
        let word = |at: usize| u32::from_le_bytes([kdt[at], kdt[at + 1], kdt[at + 2], kdt[at + 3]]);
        let count = word(12) as usize;
        let mut at = if &kdt[..4] == b"KDT1" { 16 + count * 2 } else { 80 };
        let mut tracks = Vec::new();
        for t in 0..count {
            let len = u16::from_le_bytes([kdt[16 + t * 2], kdt[17 + t * 2]]) as usize;
            tracks.push(SongTrack { events: kdt[at..at + len].to_vec() });
            at += len;
        }
        Song { time_base: word(8), tracks }
    }

    /// Our events as the translation numbers and names them.
    fn played(events: Vec<SongEvent>) -> Vec<Played> {
        events
            .into_iter()
            .map(|e| {
                let chan = (e.channel.song * 16) as u8 + e.channel.number;
                match e.what() {
                    What::NoteOn { note, velocity } => (chan, 0x90, note, velocity),
                    What::NoteOff { note } => (chan, 0x80, note, 0),
                    What::Control { control, value } => (chan, 0xB0, control, value),
                    What::Bend { value } => (chan, 0xE0, 0, value),
                    What::Program { program } => (chan, 0xC0, program, 0),
                }
            })
            .collect()
    }

    /// Songs `kdts` played at once (the first in song 0, the next in song 1), `ticks` ticks: our reader's events at
    /// each tick against the translation's, with the songs' beat counts and the tracks' timing. The number of loop
    /// backs read.
    fn compare(kdts: &[&[u8]], ticks: usize) -> usize {
        let mut ours = Songs::default();
        let mut theirs = translation::Seq::new();
        for (i, kdt) in kdts.iter().enumerate() {
            assert_eq!(ours.open(&record(kdt), 3), i as i32);
            ours.play(i as i32, false);
            theirs.play(i, kdt.to_vec());
        }
        let mut loops = 0;
        for tick in 0..ticks {
            for n in 0..kdts.len() {
                ours.read_tick(n);
            }
            theirs.read_songs();
            let want = std::mem::take(&mut theirs.played);
            loops += want.iter().filter(|e| (e.1, e.2, e.3) == (0xB0, 99, 30)).count();
            assert_eq!(played(ours.take_events()), want, "tick {tick}");
            for n in 0..kdts.len() {
                let (a, b) = (&ours.list[n], &theirs.songs[n]);
                assert_eq!((a.beat, a.master_volume, a.beat_status), (b.beat, b.master_volume, b.beat_status), "tick {tick}");
                for tr in 0..a.track_count {
                    let (x, y) = (&a.tracks[tr], &b.tracks[tr]);
                    assert_eq!(
                        (x.ended, x.delta, x.tempo, x.tempo_count, x.loop_count, x.last_note),
                        (y.ended != 0, y.delta, y.tempo2, y.tempo, y.loop_count, y.status),
                        "tick {tick} song {n} track {tr}"
                    );
                }
            }
        }
        loops
    }

    /// Every song on the player's disc, its first 600 ticks of events against the translation's; then on for 60,000
    /// ticks (about 100 seconds), through its loops.
    #[test]
    fn first_600_ticks_of_every_song() {
        let songs = disc_songs();
        assert!(songs.len() >= 30, "{} songs found", songs.len());
        let mut events = 0;
        for kdt in &songs {
            compare(&[kdt], 600);
            let mut s = Songs::default();
            s.open(&record(kdt), 3);
            s.play(0, false);
            for _ in 0..600 {
                s.read_tick(0);
            }
            events += s.take_events().len();
        }
        assert!(events > 1000, "{events} events in the first 600 ticks");
        let loops: usize = songs.iter().map(|kdt| compare(&[kdt], 60_000)).sum();
        assert!(loops > 0, "no song looped");
    }

    /// Two songs at once, read in their order each tick.
    #[test]
    fn two_songs_at_once() {
        let songs = disc_songs();
        compare(&[&songs[0], &songs[1]], 20_000);
        compare(&[&songs[5], &songs[2]], 20_000);
    }

    /// A data entry after NRPN 20 sets every track's loop count; the mark and the way back; control 118 and the
    /// silencing controls; a track ending inside a delta time stops there.
    #[test]
    fn hand_made_events() {
        // Track 0: channel 2; NRPN 20 (the loop's mark, done at the end of the tick); then a data entry of 1 (every
        // track's loop count), a note, the loop back (control 99 = 30), the end. Track 1: a control whose value is
        // past the song's end.
        let t0 = vec![0, 0xC6, 0x82, 0xE3, 20, 8, 0x86, 1 | 0x80, 60, 100, 16, 0xE3, 30, 8, 0xFF, 0];
        let t1 = vec![0, 0x81];
        let mut kdt = b"KDT1".to_vec();
        let size = 16 + 4 + t0.len() + t1.len();
        for w in [size as u32, 480, 2] {
            kdt.extend(w.to_le_bytes());
        }
        kdt.extend((t0.len() as u16).to_le_bytes());
        kdt.extend((t1.len() as u16).to_le_bytes());
        kdt.extend(&t0);
        kdt.extend(&t1);
        let loops = compare(&[&kdt], 2_000);
        // The loop back read twice: it goes back the first time (count 1); the second time the NRPN is 30 (control
        // 99's last value), so the data entry left the count at 0 and it does not.
        assert_eq!(loops, 2);
        let mut s = Songs::default();
        s.open(&record(&kdt), 3);
        s.play(0, false);
        for _ in 0..2_000 {
            s.read_tick(0);
        }
        let notes = s.take_events().iter().filter(|e| e.note_on() == Some((60, 100))).count();
        assert_eq!(notes, 2, "played, then once more after the loop back");
        assert_eq!(s.list[0].tracks[0].channel, Channel { song: 0, number: 2 });
        // The silencing controls put the song's tracks back to silent as they are read.
        let silencing = vec![0, 0x7B | 0x80, 0x80, 60, 100, 0, 0xFF, 0];
        let mut kdt = b"KDT1".to_vec();
        for w in [(18 + silencing.len()) as u32, 480, 1] {
            kdt.extend(w.to_le_bytes());
        }
        kdt.extend((silencing.len() as u16).to_le_bytes());
        kdt.extend(&silencing);
        compare(&[&kdt], 500);
    }
}
