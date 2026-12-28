// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! What a window is opened with, on every system (`mac::run_window`, `win::run_window`).

use std::time::Duration;

/// The window's options.
#[derive(Clone, Debug)]
pub struct WindowOptions {
    pub title: String,
    /// The window's inside, in points.
    pub width: f64,
    pub height: f64,
    /// Full screen at the start (the Mac's own: the green button and Cmd+Ctrl+F switch it at any time; Windows': Alt+Enter or F11).
    pub fullscreen: bool,
    /// Frames of delay the Mac's display link may hold (1: the least; 2 only if measured frames are missed). Windows'
    /// chain of pictures is the drawing's own and always holds one.
    pub frame_latency: f32,
    /// At most so many pictures a second from the start (none: the screen's own rate).
    pub most_pictures: Option<u32>,
    /// Bars each side of the game's picture from the start (`WindowAsks::set_side_bars`).
    pub side_bars: bool,
    /// A wide picture in a window from the start (`WindowAsks::set_wide`).
    pub wide: bool,
    /// A test's run ends on its own after this long. None, the player's own start: the window stays until the player
    /// closes it (or the game's own EXIT asks), however long that is.
    pub deadline: Option<Duration>,
}
