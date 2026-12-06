// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The map's messages on the screen (the facts of the translation's gfx/text.rs:325-350, :660-865 and
//! event/messages.rs): a map message shown page by page, a few glyphs a frame (all at once on a button), with its
//! timer, its voice commands and its choice; the event commands that show one. Its layout and drawing are text.rs's
//! (`lay_out_message`, `draw_message_text`, `reset_message`); its kept values are `w.events.message`, the message set
//! `w.play.message_set` (decisions MSGHOME, PLAYKEPT).

use engine::Services;
use engine::controller::Buttons;
use engine::draw2d::Canvas;

use crate::maths::Vector;
use crate::play::SESSION_FLAG_5;
use crate::text::{self, ALL_AT_ONCE, NO_CODE};
use crate::{PlayState, World};

use super::steps::{next_step, set_step, wait};

/// The map message's kept values: its lines and each line's width, its place, its voice's kind, the message shown
/// (it moves on to the next for each page), the choice's flash, the rollout (-1 waiting at a page's end), the choice
/// made (255 finished), the glyphs shown and how many more a frame, the message asked for, whether the voice must load
/// first, the choice's last, chosen and cancel entries; the message's timer (-1 none, 4.12 seconds) and the yes chosen
/// without the confirm sound; the spoken message that ended last, and the step it was last asked on since.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MapMessage {
    pub lines: i32,
    pub line_widths: Vec<i32>,
    pub place: u8,
    pub voice: u8,
    pub current: i32,
    pub flash: i16,
    pub rollout: i32,
    pub selection: i32,
    pub shown: i32,
    pub asked: i32,
    pub per_frame: i32,
    pub load_voice: bool,
    pub choice_last: i8,
    pub choice_chosen: u8,
    pub choice_cancel: i8,
    pub timer: i32,
    pub silent_yes: bool,
    pub ended: Option<(i32, u32)>,
}

impl MapMessage {
    /// Line `line`'s width (0 for a line never measured).
    pub(crate) fn width(&self, line: i32) -> i32 {
        usize::try_from(line).ok().and_then(|l| self.line_widths.get(l)).copied().unwrap_or(0)
    }

    /// Line `line`'s width to change (the list grown to hold it).
    pub(crate) fn width_mut(&mut self, line: i32) -> &mut i32 {
        let l = usize::try_from(line).unwrap_or(0);
        if self.line_widths.len() <= l {
            self.line_widths.resize(l + 1, 0);
        }
        &mut self.line_widths[l]
    }
}

/// The voice kinds: none, streamed.
const NO_VOICE: u8 = 0;
const STREAMED_VOICE: u8 = 3;

/// The message finished; what showing one returns on its first frame and each new voiced page, and while showing.
const FINISHED: i32 = 255;
const STATE_FINISHED: i32 = -1;
const STATE_SHOWING: i32 = 0;

/// The codes of the choices: of 2, of 3, yes or no; the code that shows all of the message.
const CHOICE_OF_TWO: i32 = 2;
const CHOICE_OF_THREE: i32 = 3;
const YES_OR_NO: i32 = 4;
const SHOW_ALL: i32 = 20;

/// The motor weapons' sound step each frame a message shows: their motor fades out (text.rs's 2).
const MOTOR_FADES: i8 = 2;

/// The sounds: move, cancel, confirm, at the middle and half loud; the sound request that stops the voice line.
const SOUND_MOVE: i32 = 1305;
const SOUND_CANCEL: i32 = 1306;
const SOUND_CONFIRM: i32 = 1307;
const SOUND_BALANCE: i32 = 0;
const SOUND_VOLUME: i32 = 64;
const STOP_VOICE: i32 = 19;

/// The music's voice flag (a spoken message running), in `w.sound.requests.music_flags`.
const MUSIC_VOICE: u32 = 32;

/// The actions' places in the options' controls: enter, cancel, skip.
const ENTER: usize = 0;
const CANCEL: usize = 1;
const SKIP: usize = 2;

/// The string colour of the choices not chosen; where the message's strings start.
const WHITE: i32 = 7;
const STRING_X: i32 = 40;
const STRING_Y: i32 = 160;

/// The choices' place: their x, the first's y (yes or no 2 lower), a line's height.
const CHOICE_X: i32 = 32;
const CHOICE_Y: i32 = 96;
const YES_OR_NO_Y: i32 = 98;
const CHOICE_LINE: i32 = 16;

/// The choice's flash: its period and the colour it flashes in.
const FLASH_PERIOD: i16 = 2048;

/// The player's controller: held and pressed (none with no controller).
fn pad(w: &World) -> (Buttons, Buttons) {
    w.input.pads.first().map_or((Buttons::NONE, Buttons::NONE), |p| (p.held, p.pressed))
}

/// Whether a voice line is waiting to start (the sound system's state 4: no line playing, nothing loading, a line's
/// start pending; sound/requests/tasks.rs:304-319).
fn voice_line_waiting(w: &World) -> bool {
    let r = &w.sound.requests;
    r.voice_line == 0 && r.loading == 0 && r.voice_line_pending != 0
}

/// Shows map message `message` page by page, a few glyphs a frame (all at once with a button), with its voice, timer
/// and choice. Returns -1 the frame it starts and each new page with a voice, 0 while showing, and once finished the
/// choice made plus 1 (1 the first choice) (text.rs:685-835).
///
/// Its text, its timer and its end run in time, whatever the rate: its glyphs a few each game frame the step counts
/// (two at a frame a step, four at two), its timer down by the step's time; a spoken page's timer runs from the pass its
/// voice starts (docs/notes/spoken-lines.md).
///
/// The motor weapons' power stops building while a message shows, and their motor fades out (their step 2, with
/// Harry's attack: text.rs:696-697).
pub fn draw_map_message(w: &mut World, s: &mut Services<'_>, message: i32) -> i32 {
    text::keep_font(w, s);
    let (held, pressed) = pad(w);
    let controls = w.options.controls;
    let skip = pressed.any(controls[ENTER] | controls[CANCEL]) || held.any(controls[SKIP]);
    w.harry.gas_timer = 0;
    let attack = w.items.weapon.attack as i32;
    crate::combat::weapons::step_motor_sounds(w, Some(&mut *s), attack, MOTOR_FADES);
    if w.events.message.asked != message {
        w.play.message_set = 0;
    }
    // Another message asked, spoken or not: the spoken one that ended is no longer the one kept ended.
    if w.events.message.ended.is_some_and(|(ended, _)| ended != message) {
        w.events.message.ended = None;
    }
    'state: {
        match w.play.message_set {
            0 => {
                let m = &mut w.events.message;
                m.timer = -1;
                m.choice_last = -1;
                m.choice_chosen = 0;
                m.voice = NO_VOICE;
                m.current = message;
                m.rollout = 0;
                m.selection = 0;
                m.asked = message;
                m.shown = 0;
                m.per_frame = 2;
                text::reset_message(w);
                text::lay_out_message(w, message);
                w.events.message.load_voice = true;
                w.play.message_set = w.play.message_set.wrapping_add(1);
                return STATE_FINISHED;
            }
            1 => {
                let voiced = w.sound.requests.music_flags & MUSIC_VOICE != 0;
                if voiced {
                    if voice_line_waiting(w) {
                        w.events.message.load_voice = false;
                        break 'state;
                    }
                    if w.events.message.load_voice {
                        break 'state;
                    }
                } else {
                    w.events.message.load_voice = false;
                }
                text::set_string_colour(w, WHITE);
                text::set_string_position(w, STRING_X, STRING_Y);
                let dt = w.clock.delta_time_raw;
                let m = &mut w.events.message;
                let glyphs = m.per_frame.wrapping_mul(w.clock.frames);
                m.shown = m.shown.wrapping_add(glyphs).clamp(0, ALL_AT_ONCE);
                if m.voice != NO_VOICE && m.timer > 0 {
                    m.timer = m.timer.wrapping_sub(dt).max(0);
                }
                let rollout = m.rollout;
                if rollout == -1 {
                    if m.voice == NO_VOICE {
                        w.save.count_play_time(w.clock.delta_time_raw);
                    }
                    let m = &mut w.events.message;
                    let selection = m.selection;
                    let timed_out = m.voice != NO_VOICE && m.timer == 0;
                    if selection == rollout {
                        if m.choice_last as i32 == selection {
                            // No choice: a button (unless the voice's kind is odd) or the voice's timer ends it.
                            if !(m.voice & 1 != 0 || !skip) || timed_out {
                                m.selection = FINISHED;
                                if voiced {
                                    crate::sound::request(w, s, STOP_VOICE);
                                }
                                break 'state;
                            }
                        } else if pressed.any(controls[CANCEL]) {
                            m.choice_last = selection as i8;
                            m.choice_chosen = m.choice_cancel as u8;
                            crate::sound::requests::play(w, s, SOUND_CANCEL, SOUND_BALANCE, SOUND_VOLUME);
                            let m = &mut w.events.message;
                            if m.silent_yes {
                                m.silent_yes = false;
                            }
                            m.selection = FINISHED;
                            break 'state;
                        } else if pressed.any(controls[ENTER]) {
                            m.choice_last = selection as i8;
                            if m.choice_chosen as i32 == m.choice_cancel as i32 {
                                crate::sound::requests::play(w, s, SOUND_CANCEL, SOUND_BALANCE, SOUND_VOLUME);
                            } else if !m.silent_yes {
                                crate::sound::requests::play(w, s, SOUND_CONFIRM, SOUND_BALANCE, SOUND_VOLUME);
                            }
                            let m = &mut w.events.message;
                            if m.silent_yes {
                                m.silent_yes = false;
                            }
                            m.selection = FINISHED;
                            break 'state;
                        }
                    } else if m.voice & 1 == 0 && skip && m.choice_last != 0 || timed_out {
                        if m.choice_last != -1 {
                            m.choice_last = -1;
                            m.selection = FINISHED;
                            break 'state;
                        }
                        // The next page: the next map message.
                        m.current = m.current.wrapping_add(1);
                        m.timer = m.choice_last as i32;
                        let current = m.current;
                        text::lay_out_message(w, current);
                        let m = &mut w.events.message;
                        m.shown = 0;
                        m.rollout = 0;
                        if m.voice == STREAMED_VOICE {
                            m.load_voice = false;
                            return STATE_SHOWING;
                        }
                        if voiced {
                            crate::sound::request(w, s, STOP_VOICE);
                        }
                        w.events.message.load_voice = true;
                        return STATE_FINISHED;
                    }
                } else if skip {
                    m.shown = ALL_AT_ONCE;
                }
                w.events.message.rollout = 0;
                let (current, shown) = (w.events.message.current, w.events.message.shown);
                let selection = update_choice(w, s, current as u8, shown);
                let m = &mut w.events.message;
                m.selection = selection;
                if m.selection != NO_CODE && m.selection < YES_OR_NO {
                    m.rollout = -1;
                }
            }
            _ => {}
        }
    }
    if w.events.message.selection != FINISHED {
        return STATE_SHOWING;
    }
    w.play.message_set = 0;
    w.text.half_height = false;
    w.events.message.shown = 0;
    if w.sound.requests.music_flags & MUSIC_VOICE != 0 {
        w.events.message.load_voice = true;
    }
    w.events.message.choice_chosen as i32 + 1
}

/// "Yes" chosen without the confirm sound, once.
pub fn set_silent_yes(w: &mut World, on: bool) {
    w.events.message.silent_yes = on;
}

/// Draws map message `message` up to `shown` glyphs; with a choice, draws its entries under it (the map's messages 0
/// and 1, yes and no, or the messages after it), the chosen one flashing, and moves the choice with up and down.
/// Returns the message's code: -1 at a choice or its end, 0 nothing yet, 1 the string's end (text.rs:850-905).
fn update_choice(w: &mut World, s: &mut Services<'_>, message: u8, shown: i32) -> i32 {
    let mut code = text::draw_message_text(w, s.canvas, message as i32, shown);
    let m = &mut w.events.message;
    m.flash = m.flash.wrapping_add(w.clock.delta_time_raw as i16);
    if m.flash >= FLASH_PERIOD {
        m.flash = m.flash.wrapping_sub(FLASH_PERIOD);
    }
    match code {
        -1 | NO_CODE => m.flash = 0,
        CHOICE_OF_TWO | CHOICE_OF_THREE | YES_OR_NO => {
            m.choice_last = 1;
            m.choice_cancel = if code == CHOICE_OF_THREE { 2 } else { 1 };
            if code == YES_OR_NO {
                for i in 0..2 {
                    draw_choice(w, s.canvas, i, YES_OR_NO_Y, i);
                }
                code = CHOICE_OF_TWO;
            } else {
                for i in 0..code {
                    draw_choice(w, s.canvas, i, CHOICE_Y, message as i32 + i + 1);
                }
            }
            let (_, pressed) = pad(w);
            if pressed.any(Buttons::MOVE_UP) && w.events.message.choice_chosen != 0 {
                w.events.message.flash = 0;
                w.events.message.choice_chosen = w.events.message.choice_chosen.wrapping_sub(1);
                crate::sound::requests::play(w, s, SOUND_MOVE, SOUND_BALANCE, SOUND_VOLUME);
            }
            if pressed.any(Buttons::MOVE_DOWN) && w.events.message.choice_chosen as i32 != code - 1 {
                w.events.message.flash = 0;
                w.events.message.choice_chosen = w.events.message.choice_chosen.wrapping_add(1);
                crate::sound::requests::play(w, s, SOUND_MOVE, SOUND_BALANCE, SOUND_VOLUME);
            }
            code = -1;
        }
        SHOW_ALL => m.shown = ALL_AT_ONCE,
        _ => {}
    }
    code
}

/// Choice entry `entry` drawn from map message `message`, `top` the first entry's y: flashing when chosen, else white.
fn draw_choice(w: &mut World, canvas: &mut Canvas, entry: i32, top: i32, message: i32) {
    let m = &w.events.message;
    let colour = if m.choice_chosen as i32 == entry { (m.flash as i32 >> 10) * 3 + 4 } else { WHITE };
    text::set_string_colour(w, colour);
    text::set_string_position(w, CHOICE_X, CHOICE_LINE * entry + top);
    let data = std::sync::Arc::clone(&w.data);
    let bytes = text::message_text(&data, &w.map.name, message);
    text::draw_text_up_to(w, canvas, bytes, ALL_AT_ONCE);
}

// ---- The event commands that show a message (event/messages.rs) ----

/// What drawing a map message returns once finished: the first, second and third choice.
const FIRST_CHOICE: i32 = 1;
const SECOND_CHOICE: i32 = 2;
const THIRD_CHOICE: i32 = 3;

/// Shows map message `message` until it is read, then moves the step on (`sub`: the sub-step); with `choices`, the
/// choice made picks the step (`if_first`, `if_second`, `if_third`) (event/messages.rs:25-46).
#[allow(clippy::too_many_arguments)]
pub fn show_message(
    w: &mut World,
    s: &mut Services<'_>,
    choices: bool,
    message: i32,
    if_first: i32,
    if_second: i32,
    if_third: i32,
    sub: bool,
) {
    let state = draw_map_message(w, s, message);
    if state <= STATE_SHOWING {
        return;
    }
    if !choices {
        next_step(w, sub);
        return;
    }
    if state == FIRST_CHOICE {
        set_step(w, sub, if_first);
    }
    if state == SECOND_CHOICE {
        set_step(w, sub, if_second);
    }
    if state == THIRD_CHOICE {
        set_step(w, sub, if_third);
    }
}

/// Shows spoken map message `message` (the music marked for a voice): on its first frame and at each new voiced page
/// the next voice command (`voices[line]`) goes to the sound and the line moves on; the first choice moves the step on.
/// Returns the line after (event/messages.rs:52-62).
///
/// An original bug fixed (docs/notes/spoken-lines.md): a scene keeps a spoken message up across its step change by
/// asking for it again in the step after; when the message has already ended (its timer ran out before the scene's
/// own timer moved the step on) the original begins it again with the next line's voice, and every later page takes
/// the voice after its own. On the console the disc's seek before each line kept such a message up long enough; with
/// no disc it is not. So a spoken message that has ended, asked for again on the next step with nothing else asked
/// between, stays ended: nothing shown, no voice asked, the step moved on as at its end.
pub fn show_spoken_message(w: &mut World, s: &mut Services<'_>, message: i32, voices: &[u16], line: u8) -> u8 {
    w.sound.requests.music_flags |= MUSIC_VOICE;
    let tick = w.clock.ticks;
    let m = &mut w.events.message;
    match m.ended {
        Some((ended, at)) if ended == message && tick.wrapping_sub(at) <= 1 => {
            m.ended = Some((message, tick));
            crate::next_play_step_at(w, 0);
            return line;
        }
        _ => m.ended = None,
    }
    let state = draw_map_message(w, s, message);
    if state == FIRST_CHOICE {
        w.events.message.ended = Some((message, tick));
        crate::next_play_step_at(w, 0);
    } else if state == STATE_FINISHED {
        let command = voices.get(line as usize).copied().unwrap_or(0);
        crate::sound::request(w, s, command as i32);
        return line.wrapping_add(1);
    }
    line
}

/// The wait before a door's message, 0.2 seconds (4.12); its sound's loudness.
const MESSAGE_WAIT: i32 = 819;
const LOUD: i32 = 128;

/// Plays sound `sound` at `place`, waits 0.2 s and shows map message `message` with Harry stopped, then back to
/// gameplay (a door that won't open, a noise) (event/messages.rs:68-86).
pub fn show_message_with_sound(w: &mut World, s: &mut Services<'_>, message: i32, sound: i32, place: Vector) {
    stop_time_near_the_living(w);
    match w.states.play_steps[1] {
        step @ (0 | 1) => {
            if step == 0 {
                crate::harry::freeze(w, s);
                crate::sound::requests::play_at(w, s, sound, place, LOUD, 0);
                crate::next_play_step_at(w, 1);
            }
            wait(w, MESSAGE_WAIT, true);
        }
        2 => show_message(w, s, false, message, 0, 0, 0, true),
        _ => {
            crate::harry::unfreeze(w, s, 0);
            crate::set_play_state(w, PlayState::Gameplay);
        }
    }
}

/// The characters that count as alive around: Harry's kind to the last enemy's.
const FIRST_LIVING: i32 = 1;
const LAST_LIVING: i32 = 24;

/// The world's time stops while a character of kind 1-24 lives, unless the session's switch 5 is on
/// (event/items.rs:75-87).
fn stop_time_near_the_living(w: &mut World) {
    if w.play.session_flags & SESSION_FLAG_5 != 0 {
        return;
    }
    let alive = w.chars.list.iter().any(|c| (FIRST_LIVING..=LAST_LIVING).contains(&c.kind) && c.health > 0);
    if alive {
        w.clock.delta_time = 0;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::events::testing::{map0_s00, world};
    use crate::input::Pad;
    use crate::records::maps::Message;
    use crate::text::tests::WIDTHS;

    /// map0_s00's messages 0, 1, 5, 15, 21 and 24 as its file holds them (the others empty).
    pub(crate) fn message_world() -> World {
        let mut map = map0_s00();
        map.messages = vec![Message::default(); 39];
        let texts: [(usize, &[u8]); 6] = [
            (0, b"Yes"),
            (1, b"No"),
            (5, b"There_is_a_ ~C2 First_aid_kit ~C7 . ~N Take_it? ~S4 "),
            (15, b"~J0(2.5)\tCheryl.__Where_could_you_be? ~E "),
            (21, b"~J0(2.8)\tCheryl? ~N\n\t\t\tIs_that_Cheryl!? ~E "),
            (24, b"\tI'd_better_follow_Cheryl... ~E "),
        ];
        for (i, t) in texts {
            map.messages[i].text = t.to_vec();
        }
        let mut w = world(map);
        w.text.widths = WIDTHS.to_vec();
        w.text.font = Some(engine::draw2d::TexId(1));
        // A step of two frames, its time 136.
        w.clock.frames = 2;
        w
    }

    /// One frame of `f` with fresh services; its result and the text glyphs it drew.
    pub(crate) fn frame<R>(w: &mut World, f: impl FnOnce(&mut World, &mut Services<'_>) -> R) -> (R, usize) {
        let mut pace = engine::pace::Pace::new();
        let mut loads = engine::loads::Loads::new(std::path::Path::new("/nonexistent"));
        let mut canvas = Canvas::new(crate::FIRST_SCREEN);
        let mut textures = engine::draw2d::Textures::new();
        let mut settings = engine::settings::Settings::open(std::path::Path::new("/nonexistent/settings.txt"));
        let mut saves = engine::save_files::Saves::none();
        let mut scene = engine::scene::Frame::default();
        let mut s = Services {
            pace: &mut pace,
            loads: &mut loads,
            canvas: &mut canvas,
            textures: &mut textures,
            scene: &mut scene,
            mixer: None,
            settings: &mut settings,
            saves: &mut saves,
        };
        let r = f(w, &mut s);
        let glyphs = canvas.draws().iter().filter(|d| d.kind == crate::fade::kinds::TEXT).count();
        (r, glyphs)
    }

    /// The player pressing (and holding) `buttons` this frame.
    fn press(w: &mut World, buttons: Buttons) {
        w.input.pads = vec![Pad { held: buttons, pressed: buttons, ..Pad::default() }];
    }

    fn controls(w: &mut World) {
        w.options.controls[ENTER] = Buttons::SOUTH;
        w.options.controls[CANCEL] = Buttons::EAST;
        w.options.controls[SKIP] = Buttons::START;
    }

    /// Message 15 ("Cheryl.  Where could you be?", 23 glyphs, its timer 2.5 s with voice kind 1), at two frames a step:
    /// -1 on its first step with its timer -1 and nothing drawn, then 4 more glyphs a step (2 a frame), the timer read on
    /// the first step drawn (10240) and counted down by the raw time step from the next; a button does not end it (its
    /// voice kind is odd); it ends with 1 on the step the timer reaches 0 (step 78 at 136 a step).
    #[test]
    fn message_15_by_frame() {
        let mut w = message_world();
        controls(&mut w);
        let (r, glyphs) = frame(&mut w, |w, s| draw_map_message(w, s, 15));
        assert_eq!((r, glyphs, w.events.message.timer, w.play.message_set), (-1, 0, -1, 1));
        for f in 2..7 {
            let (r, glyphs) = frame(&mut w, |w, s| draw_map_message(w, s, 15));
            assert_eq!((r, glyphs as i32, w.events.message.shown), (0, 4 * (f - 1), 4 * (f - 1)), "step {f}");
            assert_eq!(w.events.message.timer, 10240 - 136 * (f - 2), "step {f}");
            assert_eq!((w.events.message.voice, w.events.message.rollout), (1, 0));
        }
        let (_, glyphs) = frame(&mut w, |w, s| draw_map_message(w, s, 15));
        assert_eq!((glyphs, w.events.message.rollout), (23, -1), "step 7: all in, waiting at its end");
        press(&mut w, Buttons::SOUTH);
        let (r, _) = frame(&mut w, |w, s| draw_map_message(w, s, 15));
        assert_eq!(r, 0, "a button does not end a message of voice kind 1");
        w.input.pads.clear();
        let mut ended = 0;
        for f in 9..=80 {
            let (r, _) = frame(&mut w, |w, s| draw_map_message(w, s, 15));
            if r != 0 {
                assert_eq!(r, 1);
                ended = f;
                break;
            }
        }
        assert_eq!((ended, w.play.message_set, w.events.message.shown), (78, 0, 0));
    }

    /// A button shows all of the message at once; a message with no voice ends on a button at its end with 1.
    #[test]
    fn button_shows_all_and_ends() {
        let mut w = message_world();
        controls(&mut w);
        frame(&mut w, |w, s| draw_map_message(w, s, 24));
        press(&mut w, Buttons::SOUTH);
        let (r, glyphs) = frame(&mut w, |w, s| draw_map_message(w, s, 24));
        assert_eq!((r, glyphs, w.events.message.shown, w.events.message.rollout), (0, 24, ALL_AT_ONCE, -1));
        w.input.pads.clear();
        let (r, _) = frame(&mut w, |w, s| draw_map_message(w, s, 24));
        assert_eq!(r, 0, "no button: still showing");
        press(&mut w, Buttons::SOUTH);
        let (r, _) = frame(&mut w, |w, s| draw_map_message(w, s, 24));
        assert_eq!((r, w.events.message.selection), (1, FINISHED));
    }

    /// Yes or no (message 5): the choice's entries drawn under it (the map's messages 0 and 1); down moves to "No",
    /// enter picks it: the choice made (1) plus 1.
    #[test]
    fn choice_plus_one() {
        let mut w = message_world();
        controls(&mut w);
        frame(&mut w, |w, s| draw_map_message(w, s, 5));
        press(&mut w, Buttons::SOUTH);
        let (r, glyphs) = frame(&mut w, |w, s| draw_map_message(w, s, 5));
        // "Thereisa" 8, "First" 5, "aid" 3, "kit" 3, "." 1, "Take" 4, "it?" 3; "Yes" and "No".
        assert_eq!((r, glyphs), (0, 27 + 5));
        assert_eq!((w.events.message.choice_last, w.events.message.choice_cancel, w.events.message.rollout), (1, 1, -1));
        press(&mut w, Buttons::MOVE_DOWN);
        frame(&mut w, |w, s| draw_map_message(w, s, 5));
        assert_eq!(w.events.message.choice_chosen, 1);
        press(&mut w, Buttons::SOUTH);
        let (r, _) = frame(&mut w, |w, s| draw_map_message(w, s, 5));
        assert_eq!(r, 2);
    }

    /// A spoken message: on its first frame its voice command goes to the sound and the line moves on; the music marked
    /// for a voice keeps the message waiting for the voice to load.
    #[test]
    fn voiced_line_command() {
        let mut w = message_world();
        w.sound.requests.recording = true;
        let voices = [4109, 4131, 4132];
        let (line, _) = frame(&mut w, |w, s| show_spoken_message(w, s, 21, &voices, 0));
        assert_eq!(line, 1);
        assert_eq!(w.sound.requests.made, vec![4109]);
        assert_eq!(w.sound.requests.music_flags & MUSIC_VOICE, MUSIC_VOICE);
        assert!(w.events.message.load_voice);
        let (line, glyphs) = frame(&mut w, |w, s| show_spoken_message(w, s, 21, &voices, line));
        assert_eq!((line, glyphs), (1, 0), "waiting for the voice to load: nothing drawn");
    }

    /// The play time (text.rs:745-747): a message with no voice waiting at its page's end adds the frame's raw step
    /// to it; while its glyphs are still coming, or a voiced message waits at its end, it adds none.
    #[test]
    fn play_time_while_waiting() {
        let mut w = message_world();
        controls(&mut w);
        w.clock.delta_time_raw = 136;
        frame(&mut w, |w, s| draw_map_message(w, s, 24));
        let before = w.save.play_time;
        frame(&mut w, |w, s| draw_map_message(w, s, 24));
        assert_eq!((w.events.message.rollout, w.save.play_time), (0, before), "glyphs still coming");
        press(&mut w, Buttons::SOUTH);
        frame(&mut w, |w, s| draw_map_message(w, s, 24));
        assert_eq!(w.events.message.rollout, -1);
        w.input.pads.clear();
        let before = w.save.play_time;
        frame(&mut w, |w, s| draw_map_message(w, s, 24));
        assert_eq!(w.save.play_time, before.wrapping_add(136), "no voice, waiting at its end");

        let mut w = message_world();
        controls(&mut w);
        w.clock.delta_time_raw = 136;
        for _ in 0..13 {
            frame(&mut w, |w, s| draw_map_message(w, s, 15));
        }
        assert_eq!((w.events.message.voice, w.events.message.rollout), (1, -1));
        let before = w.save.play_time;
        frame(&mut w, |w, s| draw_map_message(w, s, 15));
        assert_eq!(w.save.play_time, before, "a voiced message waiting at its end");
    }

    /// While a message shows the motor weapons' motor fades out (text.rs:696-697, their step 2): the chainsaw's motor
    /// running at full, a message's frame takes its volume down by the frame's time and its sound off.
    #[test]
    fn motor_fades_while_a_message_shows() {
        use crate::combat::weapons::{attack::CHAINSAW, step_motor_sounds};
        let mut w = message_world();
        controls(&mut w);
        w.items.weapon.attack = CHAINSAW as i8;
        w.clock.delta_time = 68 * 4;
        frame(&mut w, |w, s| step_motor_sounds(w, Some(s), CHAINSAW, 0));
        assert!(w.combat.motor.running());
        frame(&mut w, |w, s| draw_map_message(w, s, 24));
        assert_eq!(w.combat.motor.volume, 28);
        assert!(!w.combat.motor.running());
    }

    /// A spoken message that has ended, asked for again on the next step, stays ended: nothing drawn, no voice asked,
    /// the step moved on again. Asked for after a step without it, it begins anew with the next voice.
    #[test]
    fn a_spoken_message_asked_again_after_its_end_stays_ended() {
        let mut w = message_world();
        controls(&mut w);
        w.sound.requests.recording = true;
        let voices = [4109, 4131];
        let say = |w: &mut World, tick: u32, line: u8| {
            w.clock.ticks = tick;
            frame(w, |w, s| show_spoken_message(w, s, 15, &voices, line))
        };
        let (mut line, _) = say(&mut w, 0, 0);
        assert_eq!(line, 1);
        w.events.message.load_voice = false;
        let step = w.states.play_steps[0];
        let mut tick = 1;
        while w.states.play_steps[0] == step {
            line = say(&mut w, tick, line).0;
            tick += 1;
            assert!(tick < 200, "the message did not end");
        }
        assert_eq!((line, w.states.play_steps[0]), (1, step + 1), "ended: the step on");
        let made = w.sound.requests.made.clone();
        assert_eq!(made, [4109, 19]);
        for n in 0..2 {
            assert_eq!(say(&mut w, tick + n, line), (1, 0), "asked again on the next step: nothing drawn");
            assert_eq!(w.states.play_steps[0], step + 2 + n as i32, "the step on, as at its end");
        }
        assert_eq!(w.sound.requests.made, made, "no voice asked");
        assert_eq!(say(&mut w, tick + 3, line).0, 2, "after a step without it: begun anew, the next voice asked");
        assert_eq!(w.sound.requests.made, [4109, 19, 4131]);
    }

    /// Another message shown between, spoken or not, and the one that ended is no longer kept ended: asked again on
    /// the next step, it begins anew.
    #[test]
    fn another_message_between_lets_an_ended_one_begin_anew() {
        let mut w = message_world();
        controls(&mut w);
        w.events.message.ended = Some((15, 10));
        w.clock.ticks = 11;
        frame(&mut w, |w, s| draw_map_message(w, s, 24));
        assert_eq!(w.events.message.ended, None, "another message drawn");
        w.sound.requests.recording = true;
        frame(&mut w, |w, s| show_spoken_message(w, s, 15, &[4109], 0));
        assert_eq!(w.sound.requests.made, [4109], "begun anew, its voice asked");
    }

    /// The message's state kept from one frame to the next in `w.events.message`.
    #[test]
    fn state_kept_between_frames() {
        let mut w = message_world();
        frame(&mut w, |w, s| draw_map_message(w, s, 24));
        assert_eq!((w.events.message.asked, w.events.message.current, w.events.message.timer), (24, 24, -1));
        let before = w.events.message.clone();
        frame(&mut w, |w, s| draw_map_message(w, s, 24));
        assert_eq!(w.events.message.shown, before.shown + 4, "2 glyphs a frame, the step's two");
        w.clock.frames = 1;
        frame(&mut w, |w, s| draw_map_message(w, s, 24));
        assert_eq!(w.events.message.shown, before.shown + 6, "a step of one frame: 2");
        // Another message asked starts over.
        frame(&mut w, |w, s| draw_map_message(w, s, 15));
        assert_eq!((w.events.message.asked, w.events.message.shown, w.play.message_set), (15, 0, 1));
    }
}
