// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The voice lines, streamed music and movie sound as sound of ours (decision XA): each a record `streams/<name>` of
//! 16-bit PCM at its own rate, mono or stereo, converted once from the player's disc; and `streams/voice_lines`, the
//! game's voice lines by number, each naming the record that holds it, the frame of that record it starts at and its
//! length as the game's table gives it (in the game's frames; the game's own rules add to it).

use std::path::Path;

use engine::named::{Field, Named, Record, Visitor, read_record};

/// The voice lines' table's record name.
pub const VOICE_LINES: &str = "voice_lines";

/// A stream of sound: 16-bit PCM at its own rate, a stereo stream's frames left then right.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StreamRecord {
    /// Frames a second (37,800 or 18,900).
    pub rate: u32,
    pub stereo: bool,
    pub pcm: Vec<i16>,
}

impl StreamRecord {
    /// Its frames (a stereo frame is a left and a right sample).
    pub fn frames(&self) -> usize {
        if self.stereo { self.pcm.len() / 2 } else { self.pcm.len() }
    }
}

/// A voice line the game plays: the stream holding it (empty: the game has no line by that number), the frame of that
/// stream it starts at, and its length in the game's frames as the game's table gives it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VoiceLine {
    pub stream: String,
    pub from: u32,
    pub length: u32,
}

/// The game's voice lines by number (line 0 none).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VoiceLines {
    pub lines: Vec<VoiceLine>,
}

/// The voice lines read once; each line's stream read by its name when it plays.
#[derive(Clone, Debug, Default)]
pub struct Streams {
    pub lines: Vec<VoiceLine>,
}

impl Streams {
    /// The voice lines' table from the records under `data`.
    pub fn read(data: &Path) -> std::io::Result<Streams> {
        let table: VoiceLines = read_record(data, VOICE_LINES)?;
        Ok(Streams { lines: table.lines })
    }

    /// Voice line `n`, None when the game has no line by that number.
    pub fn line(&self, n: u16) -> Option<&VoiceLine> {
        self.lines.get(n as usize).filter(|l| !l.stream.is_empty())
    }

    /// The stream named `name` from the records under `data`.
    pub fn stream(data: &Path, name: &str) -> std::io::Result<StreamRecord> {
        read_record(data, name)
    }
}

impl Named for StreamRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.rate.visit_field("rate", v);
        self.stereo.visit_field("stereo", v);
        let mut bytes: Vec<u8> = self.pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
        bytes.visit_field("pcm", v);
        self.pcm = bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
    }
}

impl Record for StreamRecord {
    const KIND: &'static str = "streams";
}

impl Named for VoiceLine {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.stream.visit_field("stream", v);
        self.from.visit_field("from", v);
        self.length.visit_field("length", v);
    }
}

impl Named for VoiceLines {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.lines.visit_field("lines", v);
    }
}

impl Record for VoiceLines {
    const KIND: &'static str = "streams";
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::named::write_record;

    /// A stream and the lines' table read back as written; a line with no stream is none.
    #[test]
    fn read_back() {
        let data = std::env::temp_dir().join(format!("sh-streams-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let mut stream = StreamRecord { rate: 37_800, stereo: true, pcm: vec![1, -1, 32_767, -32_768] };
        write_record(&data, "a", &mut stream).unwrap();
        assert_eq!(Streams::stream(&data, "a").unwrap(), stream);
        assert_eq!(stream.frames(), 2);
        let line = VoiceLine { stream: "a".into(), from: 1, length: 60 };
        let mut table = VoiceLines { lines: vec![VoiceLine::default(), line.clone()] };
        write_record(&data, VOICE_LINES, &mut table).unwrap();
        let streams = Streams::read(&data).unwrap();
        assert_eq!(streams.line(0), None);
        assert_eq!(streams.line(1), Some(&line));
        assert_eq!(streams.line(2), None);
        let _ = std::fs::remove_dir_all(&data);
    }
}
