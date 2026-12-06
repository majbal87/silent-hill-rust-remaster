// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The movies, converted once into frames of ours with their sound and show times (decision MOVIE-DATA; the owner,
//! Nov 2: a movie is a video): the record `movies/<name>` holds each frame, in order, with its frame number, its size
//! and its show time (the engine's game frames, 59.8173 a second, from the first frame to this one by the movie's own
//! clock: a video's, its frames at their own times, its sound with them), and the movie's sound (16-bit PCM at its
//! own rate, started with the first frame). Each frame's picture is a record of its own,
//! `movie_pictures/<name>-<place>` (its place in the movie's list, from 0): an RGB picture (8 bits a channel, rows top to bottom) compressed with zstd,
//! read by the movie player's own stream a few ahead of its show time, as a video streams. A frame is shown from the
//! first frame of ours whose count since the first frame shown reaches its show time. A movie also holds its last
//! picture's hold (the frames its last picture stays after its show time, until its last sector is read).
//!
//! Every movie the game plays is here (`NUMBERED`, the intro's two cuts): the game numbers its movies back from its
//! last movie file (movie n is that file less n).

use std::path::Path;

use engine::named::{Field, Named, Record, Visitor, read_record};

use super::streams::StreamRecord;

/// The intro's record name, and its other cut's (played once an ending is reached).
pub const INTRO: &str = "intro";
pub const INTRO_AFTER_ENDING: &str = "intro_after_ending";
/// The opening movie's record name.
pub const OPENING: &str = "opening";
/// map0_s00's event movie's record name (Cheryl spotted).
pub const CHERYL_SPOTTED: &str = "cheryl_spotted";

/// The game's movies by its numbers, 0 to 17: each one's record name (17 the opening, 16 Cheryl spotted, 15 to 4 the
/// maps' event movies, 3 to 1 the endings', 0 the movie after the ending).
pub const NUMBERED: [&str; 18] = [
    "movie_0", "movie_1", "movie_2", "movie_3", "movie_4", "movie_5", "movie_6", "movie_7", "movie_8", "movie_9",
    "movie_10", "movie_11", "movie_12", "movie_13", "movie_14", "movie_15", CHERYL_SPOTTED, OPENING,
];

/// The record name of the game's movie `movie`, None for a number the game has no movie for.
pub fn name_of(movie: u32) -> Option<&'static str> {
    NUMBERED.get(movie as usize).copied()
}

/// One frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MovieFrame {
    /// Its number in the movie.
    pub number: u32,
    /// The game's frames from the first frame to this one, by the movie's own clock.
    pub show: u32,
    pub width: u16,
    pub height: u16,
}

/// A frame's picture: its RGB picture, zstd-compressed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MoviePicture {
    pub rgb: Vec<u8>,
}

impl MoviePicture {
    /// The record name of the picture of movie `movie`'s frame at `place` in its list.
    pub fn name(movie: &str, place: usize) -> String {
        format!("{movie}-{place}")
    }

    /// Its picture as solid texels (red, green, blue, alpha), however big: the frame's size is checked by its user.
    pub fn texels(&self) -> std::io::Result<Vec<[u8; 4]>> {
        let rgb = zstd::stream::decode_all(self.rgb.as_slice())?;
        Ok(rgb.chunks_exact(3).map(|p| [p[0], p[1], p[2], engine::draw2d::Texel::SOLID]).collect())
    }

    /// Its RGB picture, `width` x `height` x 3 bytes.
    pub fn picture(&self, width: u16, height: u16) -> std::io::Result<Vec<u8>> {
        let size = width as usize * height as usize * 3;
        let rgb = zstd::bulk::decompress(&self.rgb, size)?;
        if rgb.len() != size {
            let why = format!("a movie picture of {} bytes, not {size}", rgb.len());
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, why));
        }
        Ok(rgb)
    }
}

/// A movie: its frames, in order, and its sound.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MovieRecord {
    /// The frames its last picture is held after its show time: until the movie's own clock (its sound's, the clock
    /// every frame's show time is on) reaches the end of the last frame's data in the movie, where the player leaves its
    /// loop. The movie's own time, as a video's length is; no drive's speed is in it.
    pub hold: u32,
    pub frames: Vec<MovieFrame>,
    pub sound: StreamRecord,
}

impl MovieRecord {
    /// The movie `name` from the records under `data`.
    pub fn read(data: &Path, name: &str) -> std::io::Result<MovieRecord> {
        read_record(data, name)
    }

    /// The frame to show when `count` of the game's frames have passed since the first frame shown: the last whose
    /// show time `count` reaches (None before the first).
    pub fn frame_at(&self, count: u32) -> Option<&MovieFrame> {
        let shown = self.frames.partition_point(|f| f.show <= count);
        shown.checked_sub(1).map(|i| &self.frames[i])
    }
}

/// The movies, read when one plays.
#[derive(Clone, Debug, Default)]
pub struct Movies {}

impl Named for MovieFrame {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.number.visit_field("number", v);
        self.show.visit_field("show", v);
        self.width.visit_field("width", v);
        self.height.visit_field("height", v);
    }
}

impl Named for MoviePicture {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.rgb.visit_field("rgb", v);
    }
}

impl Record for MoviePicture {
    const KIND: &'static str = "movie_pictures";
}

impl Named for MovieRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.hold.visit_field("hold", v);
        self.frames.visit_field("frames", v);
        self.sound.visit_field("sound", v);
    }
}

impl Record for MovieRecord {
    const KIND: &'static str = "movies";
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::named::{read_record, write_record};

    /// A movie read back as written, its hold included; a frame's picture record by its name, its picture back from
    /// its compressed bytes (a wrong size refused); the frame
    /// shown by count; the record names by movie number.
    #[test]
    fn read_back() {
        let data = std::env::temp_dir().join(format!("sh-movies-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let picture: Vec<u8> = (0..2 * 3 * 3).map(|i| i as u8).collect();
        let frame = |number, show| MovieFrame { number, show, width: 2, height: 3 };
        let mut pictured = MoviePicture { rgb: zstd::bulk::compress(&picture, 3).unwrap() };
        write_record(&data, &MoviePicture::name(OPENING, 1), &mut pictured).unwrap();
        let back_picture: MoviePicture = read_record(&data, "opening-1").unwrap();
        let mut movie = MovieRecord {
            hold: 6,
            frames: vec![frame(1, 0), frame(2, 4), frame(4, 12)],
            sound: StreamRecord { rate: 37_800, stereo: true, pcm: vec![1, -1] },
        };
        write_record(&data, OPENING, &mut movie).unwrap();
        let back = MovieRecord::read(&data, OPENING).unwrap();
        assert_eq!(back, movie);
        assert_eq!(back_picture.picture(2, 3).unwrap(), picture);
        assert!(back_picture.picture(3, 3).is_err());
        let at = |count| back.frame_at(count).map(|f| f.number);
        assert_eq!([at(0), at(3), at(4), at(11), at(12), at(500)], [Some(1), Some(1), Some(2), Some(2), Some(4), Some(4)]);
        assert_eq!(MovieRecord::default().frame_at(0), None);
        assert_eq!([name_of(17), name_of(16), name_of(15), name_of(0), name_of(18)],
            [Some(OPENING), Some(CHERYL_SPOTTED), Some("movie_15"), Some("movie_0"), None]);
        let texels = back_picture.texels().unwrap();
        assert_eq!((texels.len(), texels[1]), (6, [3, 4, 5, 255]));
        let _ = std::fs::remove_dir_all(&data);
    }
}
