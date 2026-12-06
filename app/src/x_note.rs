// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The X note (the owner's, from Version 1; its size and place his, SH Studio's X Note page: note.txt): the window's
//! note and the two things it speaks for, in the window only (a replay never holds or skips by X: its pads reach the
//! game as they are).
//!
//! - Continue: after a load, while the main loading screen with Harry running is up, the game's file queue waits for the
//!   player's X (the game's `xnote::hold_loads`). The X that answers is kept from the game until it is let go.
//! - Skip: where the game looks at its skip button (a scene it lets the player skip, a movie, an ending's roll: the
//!   game counts each such look, `xnote::skippable`), holding X fills a ring over 90 frames (1.5 s); when it is full the
//!   game gets its skip button down for that frame, and held while X stays held. A tap reaches the game as always and
//!   never skips. Nothing shows until X has been held 12 frames; the note stays 2 s after X is let go, then fades over
//!   half a second. When the Controls make X the skip button, X skips at a press as the game's own.
//!
//! The rules and numbers are Version 1's (reference/v1/app/src/skip.rs, hold.rs), one step to a field.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use engine::controller::{Buttons, PadFrame};
use engine::named::{Named, Visitor};

use crate::x_note_art::{Art, Drawer, Layout, Note, NoteKind};

/// Frames the ring takes to fill (1.5 s).
const FILL: u64 = 90;
/// Frames the note stays after X is let go, then fades out over `FADE`.
const SHOWN: u64 = 120;
const FADE: u64 = 30;
/// Frames X is held before the note shows (a tap shows nothing).
const SHOW_AFTER: u64 = 12;
/// A skip check seen within this many frames keeps the moment skippable.
const RECENT: u64 = 4;
/// The player's X (the cross).
const CROSS: Buttons = Buttons::SOUTH;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Skip {
    /// X not held at a skippable moment (the note may still be fading).
    Idle,
    /// X down since frame `since`; the game sees it all the while.
    Holding { since: u64 },
    /// The skip press given to the game; `give`: the skip buttons held down for it while X stays held.
    Given { give: Buttons },
}

/// The X note's state: the load hold's and hold to skip's.
pub struct XNote {
    /// The window's (else nothing here acts).
    pub on: bool,
    /// Frames stepped.
    frame: u64,
    /// X down at the last frame.
    x_down: bool,
    /// X hidden from the game until it is let go (the load hold's answer).
    masked: bool,
    /// The load hold answered in this loading screen.
    answered: bool,
    /// The load hold is up (a read kept, the note shown).
    up: bool,
    skip: Skip,
    checks: Option<u64>,
    last_check: Option<u64>,
    /// X down at a skippable moment as of the last frame.
    down: bool,
    /// The frame X was let go and whether the ring was full then (a note shown only).
    let_go: Option<(u64, bool)>,
}

impl Default for XNote {
    fn default() -> XNote {
        XNote { on: false, frame: 0, x_down: false, masked: false, answered: false, up: false, skip: Skip::Idle, checks: None, last_check: None, down: false, let_go: None }
    }
}

impl XNote {
    /// Before the game's step: the load hold set for it, the pads as the game gets them (X kept from it after the hold's
    /// answer; its skip button added once X's ring is full).
    pub fn before(&mut self, w: &mut game::World, pads: &[PadFrame]) -> Vec<PadFrame> {
        self.frame += 1;
        let frame = self.frame;
        let raw = pads.first().map_or(Buttons::NONE, |p| p.buttons);
        let x = raw.any(CROSS);
        let pressed = x && !self.x_down;
        self.x_down = x;

        // The load hold: up while the main loading screen with Harry running waits for a read; X answers it.
        let place = game::xnote::load_hold_place(w);
        if !place {
            self.answered = false;
        }
        if self.up && pressed {
            self.answered = true;
            self.masked = true;
        }
        self.up = false;
        game::xnote::hold_loads(w, place && !self.answered);

        // Hold to skip.
        let checks = game::xnote::skip_checks();
        if self.checks.is_some_and(|n| n != checks) {
            self.last_check = Some(frame);
        }
        self.checks = Some(checks);
        let now = self.last_check.is_some_and(|f| frame <= f + RECENT);
        let skip = game::xnote::skip_buttons(w);
        // X starts a hold unless the Controls make it the skip button (a press of it skips as the game's own), and not
        // while the load hold hides it.
        let can = !skip.any(CROSS) && skip != Buttons::NONE && !self.masked;
        let down = x && can;
        let started = down && !self.down;
        self.down = down;
        let mut give = Buttons::NONE;
        match self.skip {
            Skip::Idle if started && now => self.skip = Skip::Holding { since: frame },
            Skip::Holding { since } => {
                if !x || !now {
                    // Released before the ring filled, or the scene's moment passed: the ring starts over.
                    self.skip = Skip::Idle;
                    self.let_go = (frame >= since + SHOW_AFTER).then_some((frame, false));
                } else if frame - since >= FILL {
                    self.skip = Skip::Given { give: skip };
                    give = skip;
                }
            }
            Skip::Given { give: held } => {
                if !x {
                    self.skip = Skip::Idle;
                    self.let_go = Some((frame, true));
                } else {
                    give = held;
                }
            }
            Skip::Idle => {}
        }
        if self.masked && !x {
            self.masked = false;
        }

        let mut out = pads.to_vec();
        if self.masked || give != Buttons::NONE {
            if out.is_empty() {
                out.push(PadFrame::default());
            }
            out[0].buttons = Buttons((out[0].buttons.0 & !(if self.masked { CROSS.0 } else { 0 })) | give.0);
        }
        out
    }

    /// After the game's step: the load hold up (a read kept behind the loading screen) and the note for this frame.
    pub fn after(&mut self, w: &game::World) -> Option<Note> {
        let held = game::xnote::load_hold_place(w) && !self.answered;
        self.up = held && game::xnote::loads_waiting(w);
        if self.up {
            return Some(Note::CONTINUE);
        }
        self.skip_note()
    }

    fn skip_note(&self) -> Option<Note> {
        let frame = self.frame;
        let (fill, alpha) = match (self.skip, self.let_go) {
            (Skip::Holding { since }, _) if frame >= since + SHOW_AFTER => ((frame - since) as f32 / FILL as f32, 1.0),
            (Skip::Given { .. }, _) => (1.0, 1.0),
            (Skip::Idle, Some((at, full))) if frame < at + SHOWN + FADE => {
                let gone = frame - at;
                (if full { 1.0 } else { 0.0 }, if gone < SHOWN { 1.0 } else { 1.0 - (gone - SHOWN) as f32 / FADE as f32 })
            }
            _ => return None,
        };
        Some(Note { kind: NoteKind::Skip, button: 14, fill: (fill.min(1.0) * 255.0).round() as u8, alpha: (alpha * 255.0).round() as u8 })
    }
}

// ------------------------------------------------------------------------------------------------- the drawing

/// The owner's note file: SH Studio's X Note page's save (SH_NOTE_FILE: another file, for tests); with no SH Studio's,
/// the app's own copy (inside.rs). Only read.
fn note_file() -> PathBuf {
    match std::env::var_os("SH_NOTE_FILE") {
        Some(p) => PathBuf::from(p),
        None => {
            let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from);
            crate::inside::or_carried(home.join("Library/Application Support/SH Studio").join("note.txt"), "note.txt")
        }
    }
}

/// How often the note file is checked for a new save.
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// The note made for the window: its art (read once from the converted pictures), its layout (the note file, looked at
/// once a second, a new save taken), its drawer, and the picture last made.
pub struct NoteDraw {
    data: PathBuf,
    /// The converted picture of the game's button icons (its file 1920).
    buttons_record: String,
    art: Option<Option<Art>>,
    file: PathBuf,
    layout: Layout,
    seen: Option<Option<(SystemTime, u64)>>,
    looked: Option<Instant>,
    drawer: Drawer,
    made: Option<((Note, usize, usize, Layout), Option<gpu::Overlay>)>,
}

/// The converted picture of OPTION2 (the game's button pictures): texels RGBA8.
#[derive(Default)]
struct PictureRecord {
    width: u32,
    height: u32,
    texels: Vec<u8>,
}

impl Named for PictureRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        use engine::named::Field;
        self.width.visit_field("width", v);
        self.height.visit_field("height", v);
        self.texels.visit_field("texels", v);
    }
}

fn read_art(data: &Path, record: &str) -> Option<Art> {
    let path = engine::named::file_of(data, record).ok()?;
    let bytes = std::fs::read(&path).map_err(|e| eprintln!("[note] {}: {e}: no notes", path.display())).ok()?;
    let r: PictureRecord = engine::named::decode(&bytes).map_err(|e| eprintln!("[note] {}: {e}: no notes", path.display())).ok()?;
    let art = Art::from_picture(r.width as usize, r.height as usize, &r.texels).map_err(|e| eprintln!("[note] {e}: no notes")).ok()?;
    if !art.has_word() {
        eprintln!("[note] no system font found: the words are left out");
    }
    Some(art)
}

impl NoteDraw {
    pub fn new(data: &Path, buttons_record: String) -> NoteDraw {
        NoteDraw {
            data: data.to_path_buf(),
            buttons_record,
            art: None,
            file: note_file(),
            layout: Layout::TODAY,
            seen: None,
            looked: None,
            drawer: Drawer::default(),
            made: None,
        }
    }

    /// The note file followed: read at once, then looked at once a second; a new save is taken. Gone or unreadable:
    /// today's note. Only read, never written.
    fn follow(&mut self) {
        if self.looked.is_some_and(|t| t.elapsed() < LOOK_EVERY) {
            return;
        }
        self.looked = Some(Instant::now());
        let stamp = std::fs::metadata(&self.file).ok().map(|m| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()));
        if self.seen == Some(stamp) {
            return;
        }
        self.seen = Some(stamp);
        self.layout = match stamp.map(|_| std::fs::read_to_string(&self.file)) {
            Some(Ok(text)) => Layout::parse(&text),
            _ => Layout::TODAY,
        };
        let l = self.layout;
        eprintln!("[note] {}: size {:.2}x, across {:.1}%, down {:.1}%", self.file.display(), l.factor(), l.x * 100.0, l.y * 100.0);
    }

    /// The picture over the window's `ww` x `wh` pixels for `note` (none: no note, no art, or no room for it).
    pub fn overlay(&mut self, note: Option<Note>, ww: u32, wh: u32) -> Option<gpu::Overlay> {
        let note = note?;
        self.follow();
        let (ww, wh) = (ww as usize, wh as usize);
        let key = (note, ww, wh, self.layout);
        if let Some((k, o)) = &self.made {
            if *k == key {
                return o.clone();
            }
        }
        let (data, record) = (&self.data, &self.buttons_record);
        let art = self.art.get_or_insert_with(|| read_art(data, record)).as_ref()?;
        let overlay = self.drawer.sprite_at(&note, ww, wh, self.layout, art).map(|s| {
            let rgba: Vec<u8> = s.px.iter().flat_map(|p| *p).collect();
            gpu::Overlay { x: s.x as u32, y: s.y as u32, w: s.w as u32, h: s.h as u32, rgba: Arc::new(rgba) }
        });
        self.made = Some((key, overlay.clone()));
        overlay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(b: Buttons) -> Vec<PadFrame> {
        vec![PadFrame { buttons: b, ..PadFrame::default() }]
    }

    /// Frames of a skippable moment with X held for `held` frames (the game looks at its skip button each frame); how
    /// many frames the game was given its skip button, and whether a note showed.
    fn run(held: u64) -> (u64, bool) {
        let mut w = game::World::default();
        w.options.controls[2] = Buttons::START;
        let mut x = XNote { on: true, ..XNote::default() };
        let (mut given, mut shown) = (0, false);
        for f in 0..held + 205 {
            game::xnote::skippable(true);
            let out = x.before(&mut w, &pad(if (5..5 + held).contains(&f) { CROSS } else { Buttons::NONE }));
            given += out[0].buttons.any(Buttons::START) as u64;
            shown |= x.after(&w).is_some_and(|n| n.kind == NoteKind::Skip && f < 5 + held);
        }
        (given, shown)
    }

    #[test]
    fn a_tap_never_skips_and_shows_nothing() {
        for tap in [1, 3, 10, 11] {
            assert_eq!(run(tap), (0, false), "a tap of {tap} frames");
        }
    }

    #[test]
    fn a_hold_shows_then_fills_then_skips() {
        assert_eq!(run(60), (0, true), "let go before the ring is full: shown, not skipped");
        let (given, shown) = run(200);
        assert!(shown && given > 100, "held to the end: the skip button given while X is held ({given})");
    }
}
