// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! What the game asks of the app's window, and what the window tells it back (the owner's menus, Nov 15): the title's
//! EXIT ends the app, the Graphics & Music page's Display row puts the window in or out of full screen. The game
//! writes its asks here during its step; the app takes them after the step and tells the window's full screen before
//! the next one. The game knows nothing of any window: with none (a check run, a test) nobody takes them.
//!
//! The picture's rate (the owner, Nov 26: "frame rate cap at 30, 60, 120, 240 ... or native ... that matches the
//! screen"): the page's Frame Rate row sets `frame_rate`, the app hands it to the window after each step, and the
//! window tells back its screen's rate. Only the pictures a second change: the game's steps keep their own pace.
//!
//! The readout (the owner, Dec 2: "an option inside the graphic menu ... about enabling those frame gauges ... simple,
//! just a frame rate. Other thing is just CPU, RAM or something"): the page's row sets `readout`, the app's window
//! shows it beside the picture. Off unless the player turns it on; the game itself reads none of its numbers. Where the
//! window has no room beside the picture the app tells so (`readout_no_room`), for the rows' help line.

use crate::settings::Settings;

/// What the player's computer is called in the app's own words.
pub const COMPUTER: &str = if cfg!(windows) { "PC" } else { "Mac" };

/// The pictures a second: the screen's own rate, whatever screen the window is on, or at most so many (a screen that
/// shows fewer shows its own).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FrameRate {
    #[default]
    Native,
    AtMost(u32),
}

impl FrameRate {
    /// The row's values, in its order.
    pub const ALL: [FrameRate; 5] = [FrameRate::Native, FrameRate::AtMost(240), FrameRate::AtMost(120), FrameRate::AtMost(60), FrameRate::AtMost(30)];

    /// The value `step` places on (round); one the row does not hold counts as Native.
    pub fn stepped(self, step: i32) -> FrameRate {
        let at = FrameRate::ALL.iter().position(|&r| r == self).unwrap_or(0) as i32;
        FrameRate::ALL[(at + step).rem_euclid(FrameRate::ALL.len() as i32) as usize]
    }

    /// The most pictures a second asked of the window (none: the screen's own).
    pub fn most(self) -> Option<u32> {
        match self {
            FrameRate::Native => None,
            FrameRate::AtMost(n) => Some(n),
        }
    }

    /// As the settings file keeps it: `frame_rate=native`, or the number.
    pub fn key(self) -> String {
        self.most().map_or("native".into(), |n| n.to_string())
    }

    /// The settings file's `frame_rate` (none: native; anything but the row's values: native, said).
    pub fn from_settings(settings: &Settings) -> FrameRate {
        let Some(text) = settings.get("frame_rate").map(str::trim) else { return FrameRate::Native };
        match FrameRate::ALL.iter().find(|r| r.key() == text) {
            Some(&r) => r,
            None => {
                eprintln!("[settings] frame_rate={text}: native, 240, 120, 60 or 30: native kept");
                FrameRate::Native
            }
        }
    }
}

/// The performance readout the window shows: none, the pictures a second alone, or those and the Mac's numbers (the
/// graphics card's share and speed, the processor's share, the memory in use, the watts).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Readout {
    #[default]
    Off,
    FrameRate,
    Full,
}

impl Readout {
    /// The row's values, in its order.
    pub const ALL: [Readout; 3] = [Readout::Off, Readout::FrameRate, Readout::Full];

    /// The value `step` places on (round).
    pub fn stepped(self, step: i32) -> Readout {
        let at = Readout::ALL.iter().position(|&r| r == self).unwrap_or(0) as i32;
        Readout::ALL[(at + step).rem_euclid(Readout::ALL.len() as i32) as usize]
    }

    /// As the settings file keeps it: `readout=off`, `simple` or `full`.
    pub fn key(self) -> &'static str {
        match self {
            Readout::Off => "off",
            Readout::FrameRate => "simple",
            Readout::Full => "full",
        }
    }

    /// The settings file's `readout` (none: off; anything but the row's values: off, said).
    pub fn from_settings(settings: &Settings) -> Readout {
        let Some(text) = settings.get("readout").map(str::trim) else { return Readout::Off };
        match Readout::ALL.iter().find(|r| r.key() == text) {
            Some(&r) => r,
            None => {
                eprintln!("[settings] readout={text}: off, simple or full: off kept");
                Readout::Off
            }
        }
    }
}

/// The side of the picture the readout stands on (the owner, Dec 2: "an option in the game. Do you want it left or
/// right?"; the Mac's own Metal overlay stands top right): the bar right of the picture unless set left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Right,
    Left,
}

impl Side {
    /// The other side.
    pub fn other(self) -> Side {
        match self {
            Side::Right => Side::Left,
            Side::Left => Side::Right,
        }
    }

    /// As the settings file keeps it: `readout.side=right` or `left`.
    pub fn key(self) -> &'static str {
        match self {
            Side::Right => "right",
            Side::Left => "left",
        }
    }

    /// The settings file's `readout.side` (none: right; anything else: right, said).
    pub fn from_settings(settings: &Settings) -> Side {
        match settings.get("readout.side").map(str::trim) {
            None | Some("right") => Side::Right,
            Some("left") => Side::Left,
            Some(text) => {
                eprintln!("[settings] readout.side={text}: right or left: right kept");
                Side::Right
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Asks {
    /// The game asked to end the app (the title's EXIT).
    pub quit: bool,
    /// Full screen in (true) or out, asked and not yet taken.
    pub fullscreen: Option<bool>,
    /// Whether the window is in full screen now, as the app last told.
    pub in_fullscreen: bool,
    /// The pictures a second the game asks for (the Frame Rate row; the app reads it after each step).
    pub frame_rate: FrameRate,
    /// The refreshes a second of the screen the window is on, as the app last told (0: not told, no window).
    pub screen_rate: u32,
    /// The performance readout the game asks the window to show (the Performance row; the app reads it after each
    /// step), and the side of the picture it stands on (the Side row under it).
    pub readout: Readout,
    pub readout_side: Side,
    /// The window has no room beside the picture for the readout asked (a screen no wider than 4:3, a very small
    /// window), as the app last told: nothing of it is drawn, never over the picture (the rows' help line says so).
    pub readout_no_room: bool,
}

impl Asks {
    /// The ask for the end of the app.
    pub fn ask_quit(&mut self) {
        self.quit = true;
    }

    /// Full screen in or out, asked; the window's own say follows with the next step.
    pub fn ask_fullscreen(&mut self, on: bool) {
        self.fullscreen = Some(on);
        self.in_fullscreen = on;
    }

    /// The app's side: what the game asked since the last call (quit, full screen), each given once.
    pub fn take(&mut self) -> (bool, Option<bool>) {
        (std::mem::take(&mut self.quit), self.fullscreen.take())
    }

    /// The app's side: the window's full screen as it is now.
    pub fn tell_fullscreen(&mut self, on: bool) {
        if self.fullscreen.is_none() {
            self.in_fullscreen = on;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An ask is taken once; the window's say never undoes an ask not yet taken.
    #[test]
    fn the_frame_rate_steps_round_and_is_kept_by_its_key() {
        let mut r = FrameRate::default();
        let mut seen = Vec::new();
        for _ in 0..5 {
            seen.push(r.key());
            assert_eq!(r.stepped(1).stepped(-1), r);
            r = r.stepped(1);
        }
        assert_eq!(seen, ["native", "240", "120", "60", "30"]);
        assert_eq!(r, FrameRate::Native, "round");
        assert_eq!(FrameRate::Native.stepped(-1), FrameRate::AtMost(30));
        assert_eq!((FrameRate::Native.most(), FrameRate::AtMost(60).most()), (None, Some(60)));
    }

    #[test]
    fn the_readout_steps_round_and_is_kept_by_its_key() {
        assert_eq!(Readout::default(), Readout::Off, "off unless the player turns it on");
        let keys: Vec<&str> = Readout::ALL.iter().map(|r| r.key()).collect();
        assert_eq!(keys, ["off", "simple", "full"]);
        assert_eq!((Readout::Off.stepped(1), Readout::Full.stepped(1), Readout::Off.stepped(-1)), (Readout::FrameRate, Readout::Off, Readout::Full));
        let dir = std::env::temp_dir().join(format!("engine-window-readout-{}", std::process::id()));
        let path = dir.join("settings.txt");
        assert_eq!(Readout::from_settings(&Settings::open(&path)), Readout::Off, "no file, no line: off");
        for r in Readout::ALL {
            let mut s = Settings::open(&path);
            s.set("readout", r.key());
            assert_eq!(Readout::from_settings(&s), r);
        }
        let mut s = Settings::open(&path);
        s.set("readout", "everything");
        assert_eq!(Readout::from_settings(&s), Readout::Off, "a value the row does not hold: off");
        // Its side: right unless the file says left.
        assert_eq!((Side::default(), Side::from_settings(&s)), (Side::Right, Side::Right));
        s.set("readout.side", "left");
        assert_eq!((Side::from_settings(&s), Side::Left.other(), Side::Left.key()), (Side::Left, Side::Right, "left"));
        s.set("readout.side", "up");
        assert_eq!(Side::from_settings(&s), Side::Right);
    }

    #[test]
    fn asks_are_taken_once() {
        let mut a = Asks::default();
        a.ask_fullscreen(true);
        a.tell_fullscreen(false);
        assert!(a.in_fullscreen, "the ask stands until the window takes it");
        assert_eq!(a.take(), (false, Some(true)));
        assert_eq!(a.take(), (false, None));
        a.tell_fullscreen(true);
        a.ask_quit();
        assert_eq!(a.take(), (true, None));
        assert!(a.in_fullscreen);
    }
}
