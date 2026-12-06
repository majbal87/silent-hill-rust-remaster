// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The sound requests (U8c): `request` and its branches, `control`, `queue_task`, `run_tasks`, `play`,
//! `play_with_pitch`, `stop`, `set_volumes`, the songs and their layers. A bank task asks `loads` for the bank record
//! and adds its samples to the mixer.

mod music;
mod sfx;
mod tasks;
mod volume;

pub use tasks::Requests;
pub use tasks::KeyOn;
pub use tasks::Keyed;

use engine::Services;

use crate::World;

pub fn request(world: &mut World, services: &mut Services<'_>, number: i32) {
    tasks::request(world, services, number)
}

pub fn control(world: &mut World, services: &mut Services<'_>, command: i32) {
    tasks::control(world, services, command)
}

pub fn queue_task(world: &mut World, task: i32) {
    tasks::queue_task(world, task)
}

pub fn run_tasks(world: &mut World, services: &mut Services<'_>) {
    tasks::run_tasks(world, services)
}

/// A sound effect with its balance and loudness.
pub fn play(world: &mut World, services: &mut Services<'_>, sound: i32, balance: i32, volume: i32) {
    sfx::play(world, services, sound, balance, volume)
}

/// A menu's sound, the app's own: the game's volume (its mute in the pause) does not take it.
pub fn play_own(world: &mut World, services: &mut Services<'_>, sound: i32, balance: i32, volume: i32) {
    sfx::play_own(world, services, sound, balance, volume)
}

pub fn play_with_pitch(world: &mut World, services: &mut Services<'_>, sound: i32, balance: i32, volume: i32, pitch: i32) {
    sfx::play_with_pitch(world, services, sound, balance, volume, pitch)
}

pub fn stop(world: &mut World, services: &mut Services<'_>, sound: i32) {
    sfx::stop(world, services, sound)
}

/// The music's and the effects' volumes from the options.
pub fn set_volumes(world: &mut World, services: &mut Services<'_>) {
    volume::set_volumes(world, services)
}

/// A song and its layers.
pub fn start_song(world: &mut World, services: &mut Services<'_>, song: i32) {
    music::start_song(world, services, song)
}

pub fn set_layer(world: &mut World, services: &mut Services<'_>, layer: i32, volume: i32) {
    music::set_layer(world, services, layer, volume)
}

// Added by U8c.

/// The options' voice, music and effects volumes (0-127) as given, applied at once (Options gives them as it changes
/// them).
pub fn set_volumes_to(world: &mut World, _services: &mut Services<'_>, voice: u8, music: i16, effects: u8) {
    volume::set_volumes_to(world, voice, music, effects)
}

/// The sound is idle: no voice line playing, nothing loading, no task waiting.
pub fn idle(world: &World) -> bool {
    tasks::idle(world)
}

/// The sound system set to its start (the warm boot's).
pub fn reset(world: &mut World, services: &mut Services<'_>) {
    tasks::reset(world, services)
}

/// Loads ambience `ambience` (its sound bank); whether it is other than the one loaded.
pub fn load_ambience(world: &mut World, services: &mut Services<'_>, ambience: i32) {
    music::load_ambience(world, services, ambience)
}

pub fn is_new_ambience(world: &World, ambience: i32) -> bool {
    music::is_new_ambience(world, ambience)
}

/// Starts song `song` if it is a new one; whether it is.
pub fn play_new_song(world: &mut World, services: &mut Services<'_>, song: i32) {
    music::play_new_song(world, services, song)
}

pub fn is_new_song(world: &World, song: i32) -> bool {
    music::is_new_song(world, song)
}

/// Sets up the layers of the song asked for.
pub fn set_up_song_layers(world: &mut World, services: &mut Services<'_>) {
    music::set_up_song_layers(world, services)
}

/// Layer `layer`'s volume (its first channel's).
pub fn layer_volume(world: &World, layer: i32) -> i32 {
    music::layer_volume(world, layer as u8) as i32
}

/// The layers' volumes silenced; taken from their channels.
pub fn mute_layers(world: &mut World) {
    music::mute_layers(world)
}

pub fn read_layers(world: &mut World) {
    music::read_layers(world)
}

/// The music under a menu: the radio not heard, ducked, the room's music hook run.
pub fn update_under_menu(world: &mut World, services: &mut Services<'_>) {
    music::update_under_menu(world, services)
}

// Added by sound-places (decision SOUNDREQ).

/// The ways a song's layers are asked for, and a sound at a place plays.
pub use music::{FIRST_LAYER, KEEP_ALIVE, MUTE_ALL};
pub use sfx::{ANY_DISTANCE, IN_THE_MIDDLE, UPDATE};

/// The in-game frame's music: the room's music hook run with room song 0.
pub fn update_music(world: &mut World, services: &mut Services<'_>) {
    music::update_room(world, services, 0)
}

/// One step of starting the map's song (`Requests::map_song`) as the map loads: -1 busy, 1 a step done, 0 done.
pub fn start_map_song(world: &mut World, services: &mut Services<'_>) -> i32 {
    music::start_map_song(world, services)
}

/// One frame of the song's layers: those in `layers` fading in at twice `fade` (4.12 a second), the others out at it,
/// each times its limit of 128 in `limits` (none: the game's).
pub fn update_layers(world: &mut World, services: &mut Services<'_>, layers: u32, fade: i32, limits: Option<&[u8; 8]>) {
    music::update_layers(world, services, layers, fade, limits)
}

/// One frame of an event's crossfade to song `song` on the event's sub-step; the event's next step once the song is in.
pub fn crossfade_to(world: &mut World, services: &mut Services<'_>, song: i32) {
    music::crossfade_to(world, services, song)
}

/// A voice line is playing.
pub fn voice_line_playing(world: &World) -> bool {
    tasks::voice_line_playing(world)
}

/// Seeks to voice line `line` ahead of time (its sound asked for; the line playing stopped first).
pub fn seek_voice_line(world: &mut World, line: i32) {
    tasks::seek_voice_line(world, line)
}

/// Lets the room pick the song when the map's song says so.
pub fn pick_room_song(world: &mut World, services: &mut Services<'_>) {
    music::pick_room_song(world, services)
}

/// The map's song changed to `song` (unless it keeps it, 0).
pub fn change_song(world: &mut World, song: i32) {
    music::change_song(world, song)
}

/// Sound `sound` played at `at` (x, y, z in 4.12) with `loudness` (0-255 loudest) and `flags`.
pub fn play_at(world: &mut World, services: &mut Services<'_>, sound: i32, at: [i32; 3], loudness: i32, flags: i32) {
    sfx::play_at(world, services, sound, at, loudness, flags)
}

/// Sound `sound` played at `at` with `loudness` and `flags`, or changed as it plays with `UPDATE` (`pitch` its pitch).
pub fn play_at_with_pitch(world: &mut World, services: &mut Services<'_>, sound: i32, at: [i32; 3], loudness: i32, flags: i32, pitch: i32) {
    sfx::play_at_with_pitch(world, services, sound, at, loudness, flags, pitch)
}

/// Sound `sound` played at `at` with `loudness`, quieter with distance, at pitch `pitch`.
pub fn play_pitched_at(world: &mut World, services: &mut Services<'_>, sound: i32, at: [i32; 3], loudness: i32, pitch: i8) {
    sfx::play_pitched_at(world, services, sound, at, loudness, pitch)
}

/// Sound `sound` changed as it plays at `at`: `loudness` fading with Harry's distance over `falloff`, pitch `pitch`.
pub fn update_with_falloff(world: &mut World, services: &mut Services<'_>, sound: i32, at: [i32; 3], loudness: i32, falloff: i32, pitch: i8) {
    sfx::update_with_falloff(world, services, sound, at, loudness, falloff, pitch)
}

/// Sound `sound`, playing, changed: its balance, loudness and pitch (0 its own).
pub fn update_playing(world: &mut World, services: &mut Services<'_>, sound: u16, balance: i8, loudness: u8, pitch: i8) {
    sfx::update_playing(world, services, sound, balance, loudness, pitch)
}

/// A place's stereo balance from where the camera stands (-127 left to 127 right).
pub fn stereo_balance(world: &World, at: [i32; 3]) -> i32 {
    sfx::stereo_balance(world, at)
}

/// `loudness` (0-255) made quieter by the camera's and the sound's distance from Harry.
pub fn volume_at_distance(world: &World, at: [i32; 3], loudness: i32) -> i32 {
    sfx::volume_at_distance(world, at, loudness)
}

/// Stops the radio's two loops.
pub fn stop_radio(world: &mut World, services: &mut Services<'_>) {
    sfx::stop_radio(world, services)
}

/// The requests made since the named-state line last took them, taken.
pub fn take_made(world: &mut World) -> Vec<i32> {
    std::mem::take(&mut world.sound.requests.made)
}

/// A check run's note of the sounds played directly starts (`--sound-log`).
pub fn start_keyed(world: &mut World) {
    world.sound.requests.keyed.get_or_insert_with(Vec::new);
}

/// The sounds played directly since the last call, taken (none unless `start_keyed` was called).
pub fn take_keyed(world: &mut World) -> Vec<tasks::Keyed> {
    world.sound.requests.keyed.as_mut().map(std::mem::take).unwrap_or_default()
}
