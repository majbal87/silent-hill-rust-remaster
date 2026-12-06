// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! A voice's pitch (U8b): a note in 1/128 notes, with the tone's centre note and fine tune, as a pitch in the pitch
//! table's units (4096 the sample's own rate); the pitch bend; a voice's pitch worked out and sent again.

use engine::Services;

use super::voices::{self, Command, Voice};
use crate::World;

/// The mixer's rate for a pitch in the pitch table's units.
pub(super) fn rate_of(pitch: i32) -> f32 {
    voices::rate_of(pitch as u16)
}

/// The pitch of note `note` plus `cent` 1/128 notes, for a tone whose centre note is `centre` with fine tune `fine`
/// (1/128 notes), from the pitch table (each note of an octave at each 1/128 note above it): an octave up doubles
/// it.
pub(super) fn note_pitch(pitches: &[u16], note: i16, cent: i16, centre: i16, fine: i16) -> u16 {
    let at = |i: i32| pitches.get(i as usize).copied().unwrap_or(0);
    let cents = cent.wrapping_add(fine) as i32;
    // Whole notes in it rounded toward zero, the rest (negative below zero: it reads the row before).
    let notes = cents / 128;
    let cent = cents - notes * 128;
    let above = note.wrapping_add(notes as i16).wrapping_sub(centre) as i32;
    if above >= 0 {
        let pitch = at(above % 12 * 128 + cent) as i32;
        pitch.wrapping_shl((above / 12) as u32) as u16
    } else {
        let below = (above as i16).wrapping_neg() as i32;
        let pitch = at((12 - below % 12) % 12 * 128 + cent) as i32;
        pitch.wrapping_shr(((below + 11) / 12) as u32) as u16
    }
}

/// The offset in 1/128 notes of pitch bend `bend` (0-127, 64 none) on `voice`: its tone's range down or up, 2/128
/// notes a step for each step of the bend.
pub(super) fn bend(voice: &Voice, bend: u32) -> i32 {
    let offset = if bend < 64 {
        let range = voice.bend_down as u32;
        if range == 0 {
            return 0;
        }
        (range * 2).wrapping_mul(64 - bend).wrapping_neg()
    } else if bend == 64 {
        return 0;
    } else {
        let range = voice.bend_up as u32;
        if range == 0 {
            return 0;
        }
        (range * 2).wrapping_mul(bend - 63)
    };
    offset as i16 as i32
}

/// Works out voice `vo`'s pitch and sends it when something moves it (a vibrato, modulation, portamento, random
/// pitch, a new pitch bend) or `force` asks; a vibrato whose voice's sound has ended is turned off.
pub(super) fn update(w: &mut World, services: &mut Services<'_>, vo: usize, force: bool) {
    let v = &mut w.sound.voices;
    let voice = v.voices[vo];
    let channel = v.channel_now(voice.owner);
    let moved = voice.vibrato.depth != 0
        || channel.modulation != 0
        || channel.portamento != 0
        || voice.random_speed != 0
        || channel.bend as u16 != voice.bend_used;
    if moved || force {
        v.voices[vo].bend_used = channel.bend as u16;
        let pitch = (voice.random_offset as i32)
            .wrapping_add(voice.vibrato.out as u16 as i32)
            .wrapping_add(channel.modulation_depth as u16 as i32)
            .wrapping_add(channel.portamento_depth as u16 as i32)
            .wrapping_add((voice.base_note as i32) << 7)
            .wrapping_add(bend(&voice, channel.bend as u32)) as i16;
        let pitch = note_pitch(&w.data.pitches, pitch >> 7, pitch & 0x7F, voice.centre as i16, voice.fine as i16);
        voices::send(v, services, Command::Pitch { voice: vo, pitch }, None, None);
    }
    if v.voices[vo].vibrato.depth != 0 && voices::ended(v, services, vo) {
        let vibrato = &mut v.voices[vo].vibrato;
        vibrato.depth = 0;
        vibrato.out = 0;
    }
}
