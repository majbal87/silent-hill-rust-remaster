// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! Clear Maps' finer pictures made from the player's own prepared game: the game's paper map and its marks, with our own
//! small changes on them and the owner's looks (his Maps page's, as he saved them). Nothing of the game is carried for
//! it: the walls, streets, rooms and red marks are the prepared game's; ours are the lettering, compasses, signs and
//! arrows redrawn finer (app/maps/<picture>.zst), the handwritten words (app/maps/words-<sheet>.zst), where each thing
//! is on each map and the looks' numbers (app/maps/maps.txt). tools/clear-maps writes those files and refuses any whose
//! finished pictures are not, byte for byte, the owner's own (app/maps/sums.txt).
//!
//! **A paper** (`paper`): the game's picture, 8 across and 4 down for each of its pixels; on it our changes; then the
//! looks. The picture is split into kinds of printed thing (`KINDS`) by place. In a kind's place, ink is what stands out
//! in brightness from the paper around it (`INK_STEP`; the paper: the mean of what is not ink within `AROUND`). Each kind
//! then has its look on its ink and the paper near it (`NEAR`): bolder, darker, the paper's tone and grain, sharper. A
//! kind reads the picture before the looks and writes only its own place, so no kind's look touches another's. On the
//! three sewer maps the paper and the tunnels, soft in the game's picture, are first made one flat tone each (`flat`).
//!
//! **The marks** (`marks`): each mark of the game's sheet is its ink made a smooth shape (Catmull-Rom between its texels,
//! each stroke against its own darkest ink, cut at half), held as the distance to its edge; the handwritten words' shape
//! is ours, blurred a little and cut at half. A mark is then drawn from that distance on cells of its look's size, its
//! edge moved out by the look's thickness and made steeper by its sharpness. What is kept is what it takes off white
//! paper, as the game takes its marks off the map.
//!
//! Only whole numbers and the plain operations and roots are worked with here (no powers or curves of the Mac's own
//! library, which may differ from one macOS to the next): every Mac makes the same bytes. Read by the app
//! (made_maps.rs) and by tools/clear-maps, so nothing here is of the app's own.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use engine::named::{Field, Named, Record, Visitor, read_record};
use game::GameData;
use game::records::paper_maps::FIRST_MARKINGS_FILE;

/// Finer picture's pixels for each of the game's, across and down.
pub const FINER: [usize; 2] = [8, 4];

/// The kinds of printed thing on a paper map, as app/maps/maps.txt names them: the street, place and room names; the
/// walls, outlines, doors and pointer lines; the stairs and restroom signs; the compass; the map's name card; the
/// sewers' scale; the frame's numbers and letters.
pub const KINDS: [&str; 7] = ["names", "lines", "icons", "compass", "title", "scale", "border"];
const NAMES: u8 = 0;
const LINES: u8 = 1;
const ICONS: u8 = 2;
const COMPASS: u8 = 3;
const TITLE: u8 = 4;
const SCALE: u8 = 5;
const BORDER: u8 = 6;

/// The handwritten words among the marks: the one kind whose shape is ours.
pub const WORDS: &str = "words";

/// A box on the game's picture, in its pixels, the last ones in it (left, top, right, bottom).
type Box4 = [i32; 4];

/// Our part of one paper map's picture (`MP_<picture>` in the disc's names): where its printed things are, and for a
/// sewer's the brightness its paper is told from its tunnels by.
#[derive(Default)]
struct Places {
    frame: Option<Box4>,
    title: Option<Box4>,
    compass: Option<Box4>,
    icons: Vec<Box4>,
    scales: Vec<Box4>,
    names: Vec<Box4>,
    flat: Option<f64>,
}

/// Which texels of a mark's picture a part of it has: all, or those on one side of a line across or down the sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Part {
    All,
    LeftOf(u32),
    From(u32),
    Above(u32),
    Below(u32),
}

impl Part {
    fn has(self, u: u32, v: u32) -> bool {
        match self {
            Part::All => true,
            Part::LeftOf(x) => u < x,
            Part::From(x) => u >= x,
            Part::Above(y) => v < y,
            Part::Below(y) => v >= y,
        }
    }
}

/// Our own part of Clear Maps, read from app/maps (`read`).
pub struct Own<'a> {
    places: HashMap<String, Places>,
    /// By sheet and a mark's corner on it: its kinds, each with its part of the mark's picture.
    marks: HashMap<(String, u32, u32), Vec<(String, Part)>>,
    /// By map (`""`: every map without its own) and kind: the look's numbers.
    looks: HashMap<(String, String), Vec<f64>>,
    /// The changes (`<picture>`) and the words (`words-<sheet>`), packed.
    files: HashMap<&'a str, &'a [u8]>,
}

impl<'a> Own<'a> {
    /// Our part from maps.txt's text and the packed files, each by its name without `.zst`.
    pub fn read(text: &str, packed: impl IntoIterator<Item = (&'a str, &'a [u8])>) -> Result<Own<'a>, String> {
        let mut own = Own { places: HashMap::new(), marks: HashMap::new(), looks: HashMap::new(), files: packed.into_iter().collect() };
        let mut section = (String::new(), String::new());
        for (n, line) in text.lines().enumerate() {
            let words: Vec<&str> = line.split_whitespace().collect();
            let Some(&first) = words.first().filter(|w| !w.starts_with('#')) else { continue };
            let bad = || format!("maps.txt, line {}: {line:?}", n + 1);
            if matches!(first, "paper" | "sheet" | "looks") {
                section = (first.to_string(), words.get(1).unwrap_or(&"").to_string());
                continue;
            }
            let number = |i: usize| words.get(i).and_then(|w| w.parse::<f64>().ok()).filter(|v| v.is_finite()).ok_or_else(bad);
            if section.0 == "looks" {
                let numbers = (1..words.len()).map(number).collect::<Result<Vec<_>, _>>()?;
                own.looks.insert((section.1.clone(), first.to_string()), numbers);
                continue;
            }
            if section.0 == "sheet" {
                // `<u> <v> <kind>`, or `<u> <v> <kind> <left-of|above> <where> <the other side's kind>`.
                let at = (section.1.clone(), first.parse().map_err(|_| bad())?, number(1)? as u32);
                let kind = |i: usize| words.get(i).map(|w| w.to_string()).ok_or_else(bad);
                let parts = match words.get(3).copied() {
                    None => vec![(kind(2)?, Part::All)],
                    Some("left-of") => vec![(kind(2)?, Part::LeftOf(number(4)? as u32)), (kind(5)?, Part::From(number(4)? as u32))],
                    Some("above") => vec![(kind(2)?, Part::Above(number(4)? as u32)), (kind(5)?, Part::Below(number(4)? as u32))],
                    Some(_) => return Err(bad()),
                };
                own.marks.insert(at, parts);
                continue;
            }
            if section.0 != "paper" {
                return Err(bad());
            }
            let p = own.places.entry(section.1.clone()).or_default();
            if first == "flat" {
                p.flat = Some(number(1)?);
                continue;
            }
            let place = [number(1)? as i32, number(2)? as i32, number(3)? as i32, number(4)? as i32];
            match first {
                "frame" => p.frame = Some(place),
                "title" => p.title = Some(place),
                "compass" => p.compass = Some(place),
                "icon" => p.icons.push(place),
                "scale" => p.scales.push(place),
                "name" => p.names.push(place),
                _ => return Err(bad()),
            }
        }
        Ok(own)
    }

    /// Kind `kind`'s look on map `map` (its key): the map's own, else every map's.
    fn look(&self, map: &str, kind: &str) -> Result<&[f64], String> {
        let of = |map: &str| self.looks.get(&(map.to_string(), kind.to_string()));
        of(map).or_else(|| of("")).map(Vec::as_slice).ok_or_else(|| format!("no look for {kind}"))
    }

    /// File `name` unpacked (none: not among ours).
    fn file(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        self.files.get(name).map(|packed| zstd::decode_all(*packed).map_err(|e| format!("our own {name}: {e}"))).transpose()
    }
}

/// A picture of the prepared game (the record its converter wrote): RGBA, row by row.
#[derive(Default)]
struct GamePicture {
    width: u32,
    height: u32,
    texels: Vec<u8>,
}

impl Named for GamePicture {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.width.visit_field("width", v);
        self.height.visit_field("height", v);
        self.texels.visit_field("texels", v);
    }
}

impl Record for GamePicture {
    const KIND: &'static str = "pictures";
}

impl GamePicture {
    fn read(data: &Path, record: &str) -> Result<GamePicture, String> {
        let name = record.rsplit('/').next().unwrap_or(record);
        let p: GamePicture = read_record(data, name).map_err(|e| format!("{record}: {e}"))?;
        if p.width == 0 || p.height == 0 || p.texels.len() != (p.width * p.height * 4) as usize {
            return Err(format!("{record}: a picture of {} x {} with {} bytes", p.width, p.height, p.texels.len()));
        }
        Ok(p)
    }

    fn size(&self) -> (usize, usize) {
        (self.width as usize, self.height as usize)
    }

    fn colours(&self) -> Vec<[u8; 3]> {
        self.texels.chunks_exact(4).map(|t| [t[0], t[1], t[2]]).collect()
    }
}

/// The last part of a picture's name on the disc, ours for it in app/maps (`SCL1F` of the school's first floor's).
fn short(record: &str) -> &str {
    record.rsplit('_').next().unwrap_or(record)
}

/// Paper map `map`'s two pictures in the prepared game by their records' names, the marks' none for a map without any.
fn records(game: &GameData, map: i32) -> Result<(String, Option<String>), String> {
    let paper = game.paper_maps.picture_file(map).ok_or_else(|| format!("no paper map {map}"))?;
    let marks = game.paper_maps.markings(map);
    Ok((game.record_name(paper), (marks != -1).then(|| game.record_name(FIRST_MARKINGS_FILE + marks as i32))))
}

/// A finished picture: RGB, or RGBA for the marks.
pub struct Finished {
    pub width: usize,
    pub height: usize,
    pub alpha: bool,
    pub px: Vec<u8>,
}

impl Finished {
    /// The picture's file, as SH Studio writes its own: the same bytes for the same picture.
    pub fn file(&self) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, self.width as u32, self.height as u32);
        e.set_color(if self.alpha { png::ColorType::Rgba } else { png::ColorType::Rgb });
        e.set_compression(png::Compression::Fast);
        e.write_header().and_then(|mut w| w.write_image_data(&self.px)).map_err(|e| e.to_string())?;
        Ok(out)
    }
}

// ---- The paper ------------------------------------------------------------------------------------------------------

/// The papers of the maps `maps` (each its number and key) that share one picture of the game's: the picture put together
/// and split once, then each map's looks on it (maps of the same looks share one).
pub fn papers(own: &Own, data: &Path, game: &GameData, maps: &[(i32, String)]) -> Result<Vec<Arc<Finished>>, String> {
    let Some(&(first, _)) = maps.first() else { return Ok(Vec::new()) };
    let record = records(game, first)?.0;
    let name = short(&record);
    let picture = GamePicture::read(data, &record)?;
    let places = own.places.get(name).ok_or_else(|| format!("{name}: not among our own maps"))?;
    let changes = own.file(name)?.ok_or_else(|| format!("{name}: none of our changes"))?;
    let changed = changed(&picture, places, &changes).map_err(|e| format!("{name}: {e}"))?;
    drop(changes);
    let (width, height) = (picture.width as usize * FINER[0], picture.height as usize * FINER[1]);
    let printed = Printed::split(width, height, changed, places);
    let mut made: Vec<([Look; 7], Arc<Finished>)> = Vec::new();
    maps.iter()
        .map(|(_, key)| {
            let mut looks = [PLAIN; 7];
            for (look, kind) in looks.iter_mut().zip(KINDS) {
                *look = Look::of(own.look(key, kind)?).ok_or_else(|| format!("{key}: {kind}: not a look"))?;
            }
            if let Some((_, same)) = made.iter().find(|(l, _)| *l == looks) {
                return Ok(same.clone());
            }
            let paper = Arc::new(Finished { width, height, alpha: false, px: printed.with(&looks) });
            made.push((looks, paper.clone()));
            Ok(paper)
        })
        .collect()
}

/// The game's picture as our changes are laid on it, one colour for each of its pixels, and its colours in the order they
/// first show (the changes name them by that).
fn start(picture: &GamePicture, places: &Places) -> (Vec<[u8; 3]>, Vec<[u8; 3]>) {
    let mut start = picture.colours();
    let mut colours: Vec<[u8; 3]> = Vec::new();
    for c in &start {
        if !colours.contains(c) {
            colours.push(*c);
        }
    }
    if let Some(split) = places.flat {
        flat(&mut start, picture.size().0, &colours, places, split);
    }
    (start, colours)
}

/// The game's picture finer with our changes laid on it (RGB). A changes file: how many colours of our own it has (two
/// bytes), those colours, then for each finer pixel a number, all the low bytes before the high ones: 0 the game's own
/// pixel, else a colour, the game's first (by their order in its picture), then ours.
fn changed(picture: &GamePicture, places: &Places, changes: &[u8]) -> Result<Vec<u8>, String> {
    let (w, h) = picture.size();
    let (start, mut colours) = start(picture, places);
    let (wide, high) = (w * FINER[0], h * FINER[1]);
    let ours = changes.get(..2).map_or(0, |n| usize::from(n[0]) | usize::from(n[1]) << 8);
    if changes.len() != 2 + ours * 3 + wide * high * 2 {
        return Err("our changes are not of this picture's size".into());
    }
    colours.extend(changes[2..2 + ours * 3].chunks_exact(3).map(|c| [c[0], c[1], c[2]]));
    let (low, high_bytes) = changes[2 + ours * 3..].split_at(wide * high);
    let mut out = Vec::with_capacity(wide * high * 3);
    for (i, (&a, &b)) in low.iter().zip(high_bytes).enumerate() {
        let (x, y) = (i % wide / FINER[0], i / wide / FINER[1]);
        out.extend(match usize::from(a) | usize::from(b) << 8 {
            0 => start[y * w + x],
            n => *colours.get(n - 1).ok_or("our changes name a colour that is not there")?,
        });
    }
    Ok(out)
}

/// Our changes that make `wanted` (RGB, the finer size) of the game's picture `record`, as `changed` reads them (not yet
/// packed): the project's side, for tools/clear-maps.
#[allow(dead_code)]
pub fn changes_for(own: &Own, data: &Path, record: &str, wanted: &[u8]) -> Result<Vec<u8>, String> {
    let picture = GamePicture::read(data, record)?;
    let places = own.places.get(short(record)).ok_or_else(|| format!("{record}: not among our own maps"))?;
    let (w, h) = picture.size();
    let wide = w * FINER[0];
    if wanted.len() != wide * h * FINER[1] * 3 {
        return Err(format!("{record}: the finished picture is not {} x {} times the game's", FINER[0], FINER[1]));
    }
    let (start, mut colours) = start(&picture, places);
    let games = colours.len();
    let mut numbers = Vec::with_capacity(wanted.len() / 3);
    for (i, c) in wanted.chunks_exact(3).enumerate() {
        let c = [c[0], c[1], c[2]];
        let (x, y) = (i % wide / FINER[0], i / wide / FINER[1]);
        if start[y * w + x] == c {
            numbers.push(0u16);
            continue;
        }
        let at = colours.iter().position(|k| *k == c).unwrap_or_else(|| {
            colours.push(c);
            colours.len() - 1
        });
        numbers.push(u16::try_from(at + 1).map_err(|_| format!("{record}: too many colours"))?);
    }
    let ours = &colours[games..];
    let mut out = (ours.len() as u16).to_le_bytes().to_vec();
    out.extend(ours.iter().flatten());
    out.extend(numbers.iter().map(|n| *n as u8));
    out.extend(numbers.iter().map(|n| (*n >> 8) as u8));
    Ok(out)
}

/// The three sewer maps' soft paper and tunnels each made one flat tone: of the game's own pixels inside the frame, off
/// its grid lines, the compass's dark strokes and the scale, those of little colour and middling brightness are paper or
/// tunnel by `split`; each of the two takes its own colour nearest its mean (a colour met more often a little ahead).
fn flat(px: &mut [[u8; 3]], w: usize, colours: &[[u8; 3]], places: &Places, split: f64) {
    let within = |b: &Box4, x: i32, y: i32| x >= b[0] && x <= b[2] && y >= b[1] && y <= b[3];
    let class: Vec<Option<bool>> = px
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let (x, y) = ((i % w) as i32, (i / w) as i32);
            let brightness = 0.3 * p[0] as f64 + 0.59 * p[1] as f64 + 0.11 * p[2] as f64;
            let (most, least) = (p.iter().max().unwrap(), p.iter().min().unwrap());
            let inside = places.frame.is_some_and(|f| x > f[0] && x < f[2] && y > f[1] && y < f[3]) && x % 20 != 0 && y % 40 != 0;
            let kept = places.compass.is_some_and(|c| within(&c, x, y) && brightness < 80.0) || places.scales.iter().any(|s| within(s, x, y));
            (inside && !kept && most - least <= 50 && (70.0..=175.0).contains(&brightness)).then_some(brightness >= split)
        })
        .collect();
    for light in [false, true] {
        let (mut sum, mut all, mut count) = ([0f64; 3], 0f64, vec![0usize; colours.len()]);
        for (p, _) in px.iter().zip(&class).filter(|(_, c)| **c == Some(light)) {
            all += 1.0;
            for k in 0..3 {
                sum[k] += p[k] as f64;
            }
            count[colours.iter().position(|c| c == p).unwrap()] += 1;
        }
        let mean = sum.map(|s| s / all);
        let off = |i: &usize| {
            let square = |k: usize| (colours[*i][k] as f64 - mean[k]) * (colours[*i][k] as f64 - mean[k]);
            (0..3).map(square).sum::<f64>() - 1e-3 * count[*i] as f64
        };
        let tone = (0..colours.len()).filter(|&i| count[i] > 0).min_by(|a, b| off(a).total_cmp(&off(b)));
        if let Some(tone) = tone {
            for (p, _) in px.iter_mut().zip(&class).filter(|(_, c)| **c == Some(light)) {
                *p = colours[tone];
            }
        }
    }
}

/// A kind's look on a paper, as the owner's Maps page has it.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Look {
    /// 0 as it is, 1 crisp.
    sharpness: f32,
    /// The ink's distance from the paper: 1 as it is.
    ink: f32,
    /// The paper near the ink: 0 as it is, 1 white, -1 black.
    tone: f32,
    /// The grain of the paper near the ink: 1 as it is, 0 smooth.
    grain: f32,
    /// 0 as it is, 1 the ink three finer pixels wider each way.
    emphasis: f32,
}

const PLAIN: Look = Look { sharpness: 0.0, ink: 1.0, tone: 0.0, grain: 1.0, emphasis: 0.0 };

impl Look {
    /// From maps.txt's five numbers, per cent.
    fn of(numbers: &[f64]) -> Option<Look> {
        let share = |i: usize| (numbers[i] as f32).round() / 100.0;
        (numbers.len() == 5).then(|| Look { sharpness: share(0), ink: share(1), tone: share(2), grain: share(3), emphasis: share(4) })
    }
}

/// Steps of brightness (of 255) from the paper around it that make a pixel ink.
const INK_STEP: f32 = 28.0;
/// How far the paper around a pixel reaches (finer pixels each way).
const AROUND: usize = 12;
/// How near a kind's ink the paper takes its look: whole up to the first, half up to the second, a quarter up to the
/// third (finer pixels each way).
const NEAR: [(u8, f32); 3] = [(8, 1.0), (12, 0.5), (16, 0.25)];
const FAR: u8 = 255;
/// How far a name's ink may be from its letters' colour and still be the letters' (a shop's coloured block under a name is
/// not).
const OTHER_COLOUR: f32 = 90.0;

fn brightness(p: &[u8]) -> f32 {
    0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32
}

/// For every pixel of a `w` x `h` picture, the sum of `value` over the pixels within `r` of it each way (those inside the
/// picture), handed to `each`.
fn around(w: usize, h: usize, r: usize, value: impl Fn(usize) -> [u32; 4], mut each: impl FnMut(usize, [u32; 4])) {
    let add = |a: &mut [u32; 4], b: [u32; 4]| (0..4).for_each(|k| a[k] += b[k]);
    let less = |a: &mut [u32; 4], b: [u32; 4]| (0..4).for_each(|k| a[k] -= b[k]);
    let mut down = vec![[0u32; 4]; w];
    for y in 0..r.min(h) {
        for (x, d) in down.iter_mut().enumerate() {
            add(d, value(y * w + x));
        }
    }
    for y in 0..h {
        if y + r < h {
            for (x, d) in down.iter_mut().enumerate() {
                add(d, value((y + r) * w + x));
            }
        }
        if y > r {
            for (x, d) in down.iter_mut().enumerate() {
                less(d, value((y - r - 1) * w + x));
            }
        }
        let mut sum = [0u32; 4];
        for d in &down[..r.min(w)] {
            add(&mut sum, *d);
        }
        for x in 0..w {
            if x + r < w {
                add(&mut sum, down[x + r]);
            }
            if x > r {
                less(&mut sum, down[x - r - 1]);
            }
            each(y * w + x, sum);
        }
    }
}

/// A map's picture split into kinds of printed thing.
struct Printed {
    w: usize,
    h: usize,
    rgb: Vec<u8>,
    kind: Vec<u8>,
    ink: Vec<bool>,
    /// The paper's mean colour around each pixel.
    paper: Vec<[u8; 3]>,
}

impl Printed {
    fn split(w: usize, h: usize, rgb: Vec<u8>, places: &Places) -> Printed {
        // The kinds by place, a later one over an earlier: lines everywhere, the border outside the frame, then the rest.
        let cut = |b: &Box4, more: i32| {
            let [kx, ky] = [w as i32 / 320, h as i32 / 480];
            let at = |v: i32, k: i32, most: usize| ((v * k).max(0) as usize).min(most);
            [at(b[0] - more, kx, w), at(b[1] - more, ky, h), at(b[2] + 1 + more, kx, w), at(b[3] + 1 + more, ky, h)]
        };
        let mut kind = vec![if places.frame.is_some() { BORDER } else { LINES }; w * h];
        let mut fill = |[x0, y0, x1, y1]: [usize; 4], k: u8| (y0..y1).for_each(|y| kind[y * w + x0..y * w + x1].fill(k));
        places.frame.iter().for_each(|b| fill(cut(b, 0), LINES));
        places.names.iter().for_each(|b| fill(cut(b, 2), NAMES));
        places.icons.iter().for_each(|b| fill(cut(b, 1), ICONS));
        places.scales.iter().for_each(|b| fill(cut(b, 1), SCALE));
        places.compass.iter().for_each(|b| fill(cut(b, 1), COMPASS));
        places.title.iter().for_each(|b| fill(cut(b, 1), TITLE));
        // Ink against everything around it first; then against the paper alone, twice, so the paper beside big dark
        // letters is not taken for ink.
        let light: Vec<u8> = rgb.chunks_exact(3).map(|p| brightness(p).round() as u8).collect();
        let mut ink = vec![false; w * h];
        around(w, h, AROUND, |i| [1, light[i] as u32, 0, 0], |i, [n, sum, ..]| {
            ink[i] = (light[i] as f32 - sum as f32 / n as f32).abs() > INK_STEP;
        });
        let paper_without = |ink: &[bool]| {
            let mut paper = vec![[0u8; 3]; w * h];
            let value = |i: usize| if ink[i] { [0; 4] } else { [1, rgb[i * 3] as u32, rgb[i * 3 + 1] as u32, rgb[i * 3 + 2] as u32] };
            around(w, h, AROUND, value, |i, [n, r, g, b]| {
                paper[i] = if n > 0 {
                    [r, g, b].map(|s| (s as f32 / n as f32).round() as u8)
                } else {
                    [rgb[i * 3], rgb[i * 3 + 1], rgb[i * 3 + 2]]
                };
            });
            paper
        };
        let first = paper_without(&ink);
        for (i, k) in ink.iter_mut().enumerate() {
            *k = (light[i] as f32 - brightness(&first[i])).abs() > INK_STEP;
        }
        drop(first);
        let paper = paper_without(&ink);
        // A name's ink is its letters' colour: the middle one of the sixth that stands out most.
        for [x0, y0, x1, y1] in places.names.iter().map(|b| cut(b, 2)) {
            let mut inks: Vec<(f32, usize)> = (y0..y1)
                .flat_map(|y| (x0..x1).map(move |x| y * w + x))
                .filter(|&i| ink[i] && kind[i] == NAMES)
                .map(|i| ((light[i] as f32 - brightness(&paper[i])).abs(), i))
                .collect();
            if inks.len() < 6 {
                continue;
            }
            inks.sort_by(|a, b| b.0.total_cmp(&a.0));
            let letters = [0, 1, 2].map(|c| {
                let mut v: Vec<u8> = inks[..inks.len().div_ceil(6)].iter().map(|&(_, i)| rgb[i * 3 + c]).collect();
                v.sort_unstable();
                v[v.len() / 2] as f32
            });
            for &(_, i) in &inks {
                let off = |c: usize| (rgb[i * 3 + c] as f32 - letters[c]) * (rgb[i * 3 + c] as f32 - letters[c]);
                if (0..3).map(off).sum::<f32>().sqrt() > OTHER_COLOUR {
                    ink[i] = false;
                }
            }
        }
        Printed { w, h, rgb, kind, ink, paper }
    }

    /// The picture with each kind's look.
    fn with(&self, looks: &[Look; 7]) -> Vec<u8> {
        let mut out = self.rgb.clone();
        for (k, look) in looks.iter().enumerate().filter(|(_, l)| **l != PLAIN) {
            self.lay(k as u8, look, &mut out);
        }
        out
    }

    /// Kind `k`'s look laid on `out` in the kind's own places.
    fn lay(&self, k: u8, look: &Look, out: &mut [u8]) {
        let (w, h) = (self.w, self.h);
        // The box the kind is in: only there is anything of it read as ink, or written.
        let mine = |i: &usize| self.kind[*i] == k;
        let Some([x0, y0, x1, y1]) = (0..w * h).filter(mine).fold(None, |b: Option<[usize; 4]>, i| {
            let (x, y) = (i % w, i / w);
            Some(b.map_or([x, y, x + 1, y + 1], |b| [b[0].min(x), b[1], b[2].max(x + 1), y + 1]))
        }) else {
            return;
        };
        let (bw, bh) = (x1 - x0, y1 - y0);
        let whole = |b: usize| (y0 + b / bw) * w + x0 + b % bw;
        let mut ink: Vec<bool> = (0..bw * bh).map(whole).map(|i| self.kind[i] == k && self.ink[i]).collect();
        // The kind's picture: its ink wider by the emphasis, each new pixel in the colour of the ink near it that stands
        // out most from its paper.
        let mut own = std::borrow::Cow::Borrowed(&self.rgb);
        let wider = (look.emphasis.clamp(0.0, 1.0) * 3.0).round() as usize;
        if wider > 0 {
            let to_ink = steps_to(&ink, bw, bh);
            let own = own.to_mut();
            let before = ink.clone();
            for b in (0..bw * bh).filter(|&b| !before[b] && usize::from(to_ink[b]) <= wider && self.kind[whole(b)] == k) {
                let (x, y) = (b % bw, b / bw);
                let mut best: Option<(f32, usize)> = None;
                for near in (y.saturating_sub(wider)..(y + wider + 1).min(bh)).flat_map(|y| y * bw + x.saturating_sub(wider)..y * bw + (x + wider + 1).min(bw)) {
                    if before[near] {
                        let j = whole(near);
                        let stands_out = (brightness(&self.rgb[j * 3..j * 3 + 3]) - brightness(&self.paper[j])).abs();
                        if best.is_none_or(|b| stands_out > b.0) {
                            best = Some((stands_out, j));
                        }
                    }
                }
                if let Some((_, j)) = best {
                    let i = whole(b);
                    own[i * 3..i * 3 + 3].copy_from_slice(&self.rgb[j * 3..j * 3 + 3]);
                    ink[b] = true;
                }
            }
        }
        let to_ink = steps_to(&ink, bw, bh);
        // The mean colour of the pixels within `r` of one, itself among them.
        let mean = |i: usize, r: usize| {
            let (x, y) = (i % w, i / w);
            let (mut sum, mut n) = ([0u32; 3], 0u32);
            for yy in y.saturating_sub(r)..(y + r + 1).min(h) {
                for p in own[(yy * w + x.saturating_sub(r)) * 3..(yy * w + (x + r + 1).min(w)) * 3].chunks_exact(3) {
                    (0..3).for_each(|c| sum[c] += p[c] as u32);
                    n += 1;
                }
            }
            sum.map(|s| s as f32 / n as f32)
        };
        for b in 0..bw * bh {
            let Some(&(_, share)) = NEAR.iter().find(|(reach, _)| to_ink[b] <= *reach) else { continue };
            let i = whole(b);
            if self.kind[i] != k {
                continue;
            }
            let px = [own[i * 3] as f32, own[i * 3 + 1] as f32, own[i * 3 + 2] as f32];
            let mut c = px;
            if ink[b] {
                if look.ink != 1.0 {
                    let paper = self.paper[i].map(f32::from);
                    c = [0, 1, 2].map(|n| paper[n] + (c[n] - paper[n]) * look.ink);
                }
            } else {
                if look.grain != 1.0 {
                    let m = mean(i, 2);
                    c = [0, 1, 2].map(|n| c[n] + share * ((m[n] + (c[n] - m[n]) * look.grain) - c[n]));
                }
                if look.tone != 0.0 {
                    let t = look.tone * share;
                    c = c.map(|v| if t > 0.0 { v + t * (255.0 - v) } else { v * (1.0 + t) });
                }
            }
            if look.sharpness > 0.0 {
                let m = mean(i, 1);
                c = [0, 1, 2].map(|n| c[n] + share * look.sharpness * 2.0 * (px[n] - m[n]));
            }
            (0..3).for_each(|n| out[i * 3 + n] = c[n].round().clamp(0.0, 255.0) as u8);
        }
    }
}

/// For every pixel, the steps to the nearest one of `on` (a step goes to any of the eight pixels round it), `FAR` at the
/// most.
fn steps_to(on: &[bool], w: usize, h: usize) -> Vec<u8> {
    let mut d: Vec<u8> = on.iter().map(|&o| if o { 0 } else { FAR }).collect();
    let nearer = |d: &mut [u8], i: usize, j: usize| d[i] = d[i].min(d[j].saturating_add(1));
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if x > 0 {
                nearer(&mut d, i, i - 1);
            }
            if y > 0 {
                for j in i - w - usize::from(x > 0)..=i - w + usize::from(x + 1 < w) {
                    nearer(&mut d, i, j);
                }
            }
        }
    }
    for y in (0..h).rev() {
        for x in (0..w).rev() {
            let i = y * w + x;
            if x + 1 < w {
                nearer(&mut d, i, i + 1);
            }
            if y + 1 < h {
                for j in i + w - usize::from(x > 0)..=i + w + usize::from(x + 1 < w) {
                    nearer(&mut d, i, j);
                }
            }
        }
    }
    d
}

// ---- The marks ------------------------------------------------------------------------------------------------------

/// A mark's place on its sheet: its left, its top, its width and its height, in texels.
type Sprite = [u32; 4];

/// The marks of the maps `maps` (each its number and key) that share one marks' sheet of the game's, each map's own marks
/// alone, on a clear picture of the sheet's size; none where the map has no marks.
pub fn marks(own: &Own, data: &Path, game: &GameData, maps: &[(i32, String)]) -> Result<Vec<Option<Finished>>, String> {
    let Some(record) = maps.first().map(|(m, _)| records(game, *m)).transpose()?.and_then(|r| r.1) else {
        return Ok(maps.iter().map(|_| None).collect());
    };
    let sheet = Sheet::read(own, data, &record)?;
    let mut shapes = HashMap::new();
    maps.iter().map(|(map, key)| sheet.marks_of(own, game, *map, key, &mut shapes).map_err(|e| format!("{key}: {e}"))).collect()
}

/// A marks' sheet of the game's, and our words for it.
struct Sheet {
    name: String,
    w: usize,
    h: usize,
    /// How much of the sheet's red each texel takes off the paper, 0 to 1 (its green and blue, the game's marks being
    /// red).
    ink: Vec<f64>,
    /// Our words, a bit for each finer pixel of the sheet, the first the lowest of its byte (none: a sheet without any).
    words: Option<Vec<u8>>,
}

/// Cells of a shape for each texel, across and down (twice the finer picture's), and the texels round a mark its shape
/// holds, for its edge to move out.
const CELLS: [usize; 2] = [16, 8];
const ROOM: i64 = 4;
/// How much each pixel within 4 weighs in the words' blur (a bell curve 1.5 finer pixels wide: exp(-n² / 4.5)).
const BLUR: [f32; 5] = [1.0, 0.8007374, 0.41111228, 0.13533528, 0.0285655];

/// A mark's shape: at each cell the way to its edge in finer pixels down the whole map, inside above 0.
struct Shape {
    left: f64,
    top: f64,
    w: usize,
    h: usize,
    to_edge: Vec<f32>,
}

impl Shape {
    fn from_inside(left: i64, top: i64, w: usize, h: usize, inside: Vec<bool>) -> Shape {
        let outside: Vec<bool> = inside.iter().map(|i| !i).collect();
        let (to_inside, to_outside) = (squares_to(&inside, w, h), squares_to(&outside, w, h));
        // (A cell is half a finer pixel.)
        let to_edge = (0..w * h)
            .map(|i| if inside[i] { (to_outside[i].sqrt() - 0.5) * 0.5 } else { -(to_inside[i].sqrt() - 0.5) * 0.5 })
            .collect();
        Shape { left: left as f64, top: top as f64, w, h, to_edge }
    }

    /// The way to the edge at a place on the sheet, between the four cells round it; far outside past the shape's room.
    fn at(&self, u: f64, v: f64) -> f32 {
        let (fx, fy) = ((u - self.left) * CELLS[0] as f64 - 0.5, (v - self.top) * CELLS[1] as f64 - 0.5);
        if fx < 0.0 || fy < 0.0 || fx >= (self.w - 1) as f64 || fy >= (self.h - 1) as f64 {
            return -1000.0;
        }
        let (x, y) = (fx as usize, fy as usize);
        let (ax, ay) = ((fx - x as f64) as f32, (fy - y as f64) as f32);
        let i = y * self.w + x;
        let above = self.to_edge[i] * (1.0 - ax) + self.to_edge[i + 1] * ax;
        let below = self.to_edge[i + self.w] * (1.0 - ax) + self.to_edge[i + self.w + 1] * ax;
        above * (1.0 - ay) + below * ay
    }
}

/// A kind of mark's look, as the owner's Maps page has it: its edge moved out (the game's lines of the whole map), its
/// edge steeper (0 as it is, 1 five times), and the size of its cells on the sheet (from the game's own texel at the
/// page's Pixels 0 to one finer pixel at 100).
struct MarkLook {
    thickness: f32,
    sharpness: f32,
    cell: [f64; 2],
}

impl Sheet {
    fn read(own: &Own, data: &Path, record: &str) -> Result<Sheet, String> {
        let picture = GamePicture::read(data, record)?;
        let (w, h) = picture.size();
        let ink = picture.texels.chunks_exact(4).map(|t| (f64::from(t[1] >> 3) + f64::from(t[2] >> 3)) / 62.0).collect();
        let name = short(record).to_string();
        let words = own.file(&format!("words-{name}"))?;
        if words.as_ref().is_some_and(|b| b.len() * 8 != w * FINER[0] * h * FINER[1]) {
            return Err(format!("our words for {name} are not of its size"));
        }
        Ok(Sheet { name, w, h, ink, words })
    }

    /// Map `map`'s marks: each that a story flag of the map shows, by its look on it. What a mark takes off white paper is
    /// written in its place, alpha 128 (taken off the map: the game's own way with its marks), nothing elsewhere.
    fn marks_of(&self, own: &Own, game: &GameData, map: i32, key: &str, shapes: &mut HashMap<(Sprite, Part, bool), Shape>) -> Result<Option<Finished>, String> {
        let Some(set) = usize::try_from(map).ok().and_then(|m| game.paper_maps.marking_sets.get(m)) else { return Ok(None) };
        let mut sprites: Vec<Sprite> = Vec::new();
        for p in set.marks.iter().flat_map(|m| m.pictures).filter(|&p| p != 0).filter_map(|p| set.pictures.get(usize::from(p))) {
            let s = [p.u, p.v, p.width, p.height].map(u32::from);
            if !sprites.contains(&s) {
                sprites.push(s);
            }
        }
        if sprites.is_empty() {
            return Ok(None);
        }
        let (wide, high) = (self.w * FINER[0], self.h * FINER[1]);
        let mut px = vec![0u8; wide * high * 4];
        for s in sprites {
            let parts = own.marks.get(&(self.name.clone(), s[0], s[1])).ok_or_else(|| format!("the mark at {}, {} of {} is not among ours", s[0], s[1], self.name))?;
            let mut laid = Vec::new();
            for (kind, part) in parts {
                let n = own.look(key, kind)?;
                let [thickness, sharpness, across, down] = *n else { return Err(format!("{kind}: not a mark's look")) };
                let look = MarkLook { thickness: thickness as f32, sharpness: (sharpness as f32).round() / 100.0, cell: [across, down] };
                let words = kind == WORDS;
                shapes.entry((s, *part, words)).or_insert_with(|| if words { self.words_shape(s, *part) } else { self.mark_shape(s, *part) });
                laid.push((look, (s, *part, words)));
            }
            let (x0, x1) = (s[0] as usize * FINER[0], ((s[0] + s[2]) as usize * FINER[0]).min(wide));
            let (y0, y1) = (s[1] as usize * FINER[1], ((s[1] + s[3]) as usize * FINER[1]).min(high));
            for y in y0..y1 {
                for x in x0..x1 {
                    let mut left = 255u8;
                    for (look, shape) in &laid {
                        // (Our words' cells are counted from the mark's corner, the game's from the sheet's.)
                        let from = if shape.2 { [s[0] as f64, s[1] as f64] } else { [0.0; 2] };
                        left = look.taken_off(left, &shapes[shape], from, (x as f64 + 0.5) / FINER[0] as f64, (y as f64 + 0.5) / FINER[1] as f64);
                    }
                    let taken = (31.0 - five_bits_of(left)).round().clamp(0.0, 31.0) as u8;
                    if taken > 0 {
                        px[(y * wide + x) * 4..][..4].copy_from_slice(&[0, taken << 3, taken << 3, 128]);
                    }
                }
            }
        }
        Ok(Some(Finished { width: wide, height: high, alpha: true, px }))
    }

    /// Whether texel (u, v) is one of the mark's part's.
    fn holds(s: Sprite, part: Part, u: i64, v: i64) -> bool {
        u >= s[0] as i64 && v >= s[1] as i64 && u < (s[0] + s[2]) as i64 && v < (s[1] + s[3]) as i64 && part.has(u as u32, v as u32)
    }

    /// The smooth shape of a part of one of the game's own marks.
    fn mark_shape(&self, s: Sprite, part: Part) -> Shape {
        let (left, top) = (s[0] as i64 - ROOM, s[1] as i64 - ROOM);
        let (tw, th) = ((s[2] as i64 + 2 * ROOM) as usize, (s[3] as i64 + 2 * ROOM) as usize);
        let (w, h) = (tw * CELLS[0], th * CELLS[1]);
        let ink = |x: usize, y: usize| {
            let (u, v) = (left + x as i64, top + y as i64);
            if Sheet::holds(s, part, u, v) { self.ink[v as usize * self.w + u as usize] } else { 0.0 }
        };
        // Between the texels' middles by Catmull-Rom, across then down: each cell's four texels and their weights.
        let taps = |n: usize, per: usize, len: usize| -> Vec<[(usize, f64); 4]> {
            let of = |i: usize| {
                let at = (i as f64 + 0.5) / per as f64 - 0.5;
                let first = at.floor() as i64;
                [-1, 0, 1, 2].map(|k| ((first + k).clamp(0, len as i64 - 1) as usize, catmull_rom(at - (first + k) as f64)))
            };
            (0..n).map(of).collect()
        };
        let (across, down) = (taps(w, CELLS[0], tw), taps(h, CELLS[1], th));
        let rows: Vec<f64> = (0..th).flat_map(|y| across.iter().map(move |t| t.iter().map(|&(x, k)| ink(x, y) * k).sum::<f64>())).collect();
        let fine: Vec<f64> = down.iter().flat_map(|t| (0..w).map(|x| t.iter().map(|&(y, k)| rows[y * w + x] * k).sum::<f64>())).collect();
        // Each stroke against its darkest ink within a texel each way, so thin and faint strokes keep their width.
        let most_across: Vec<f64> = (0..w * h)
            .map(|i| fine[i - (i % w).min(CELLS[0])..i - i % w + (i % w + CELLS[0] + 1).min(w)].iter().copied().fold(0.0, f64::max))
            .collect();
        let most = |i: usize| ((i / w).saturating_sub(CELLS[1])..(i / w + CELLS[1] + 1).min(h)).map(|y| most_across[y * w + i % w]).fold(0.0, f64::max);
        let inside = (0..w * h).map(|i| fine[i] / most(i).max(0.3) >= 0.5).collect();
        Shape::from_inside(left, top, w, h, inside)
    }

    /// The smooth shape of the words in a mark's part, from ours; the game's own where the sheet has none of ours.
    fn words_shape(&self, s: Sprite, part: Part) -> Shape {
        let Some(words) = &self.words else { return self.mark_shape(s, part) };
        let (left, top) = (s[0] as i64 - ROOM, s[1] as i64 - ROOM);
        let (tw, th) = ((s[2] as i64 + 2 * ROOM) as usize, (s[3] as i64 + 2 * ROOM) as usize);
        let (fw, fh) = (tw * FINER[0], th * FINER[1]);
        let ink: Vec<f32> = (0..fw * fh)
            .map(|i| {
                let (x, y) = (i % fw, i / fw);
                let (u, v) = (left + (x / FINER[0]) as i64, top + (y / FINER[1]) as i64);
                if !Sheet::holds(s, part, u, v) {
                    return 0.0;
                }
                let bit = (v as usize * FINER[1] + y % FINER[1]) * self.w * FINER[0] + u as usize * FINER[0] + x % FINER[0];
                f32::from(words[bit / 8] >> (bit % 8) & 1)
            })
            .collect();
        // Blurred across, then down.
        let weigh = |n: i64| BLUR[n.unsigned_abs() as usize];
        let all: f32 = (-4..=4).map(weigh).sum();
        let blur = |from: &[f32], along: &dyn Fn(usize, i64) -> Option<usize>| -> Vec<f32> {
            (0..fw * fh).map(|i| (-4..=4).map(|n| along(i, n).map_or(0.0, |j| from[j] * weigh(n))).sum::<f32>() / all).collect()
        };
        let across = blur(&ink, &|i, n| (i % fw).checked_add_signed(n as isize).filter(|&x| x < fw).map(|x| i - i % fw + x));
        let soft = blur(&across, &|i, n| (i / fw).checked_add_signed(n as isize).filter(|&y| y < fh).map(|y| y * fw + i % fw));
        // On the shape's cells, between the four finer pixels round each, cut at half.
        let (w, h) = (tw * CELLS[0], th * CELLS[1]);
        let [sx, sy] = [0, 1].map(|k| FINER[k] as f64 / CELLS[k] as f64);
        let at = |x: i64, y: i64| if x < 0 || y < 0 || x >= fw as i64 || y >= fh as i64 { 0.0 } else { soft[y as usize * fw + x as usize] };
        let inside = (0..w * h)
            .map(|i| {
                let (fx, fy) = (((i % w) as f64 + 0.5) * sx - 0.5, ((i / w) as f64 + 0.5) * sy - 0.5);
                let (ax, ay) = ((fx - fx.floor()) as f32, (fy - fy.floor()) as f32);
                let (x, y) = (fx.floor() as i64, fy.floor() as i64);
                let above = at(x, y) * (1.0 - ax) + at(x + 1, y) * ax;
                let below = at(x, y + 1) * (1.0 - ax) + at(x + 1, y + 1) * ax;
                above * (1.0 - ay) + below * ay >= 0.5
            })
            .collect();
        Shape::from_inside(left, top, w, h, inside)
    }
}

impl MarkLook {
    /// What is left of the paper's green and blue (8 bits, `before` it) at the place (u, v) of the sheet once the mark of
    /// this shape is drawn there, its cells counted from `from`.
    fn taken_off(&self, before: u8, shape: &Shape, from: [f64; 2], u: f64, v: f64) -> u8 {
        let middle = |at: f64, from: f64, cell: f64| from + (((at - from) / cell).floor() + 0.5) * cell;
        let to_edge = shape.at(middle(u, from[0], self.cell[0]), middle(v, from[1], self.cell[1])) as f64 + self.thickness as f64 * FINER[1] as f64;
        let cell = (self.cell[0] * FINER[0] as f64 + self.cell[1] * FINER[1] as f64) / 2.0;
        let mut cover = (0.5 + to_edge / cell.max(1.0)).clamp(0.0, 1.0) as f32;
        if cover <= 0.0 {
            return before;
        }
        if self.sharpness > 0.0 {
            cover = ((cover - 0.5) * (1.0 + 4.0 * self.sharpness) + 0.5).clamp(0.0, 1.0);
        }
        eight_bits_of((five_bits_of(before) - cover * 31.0).max(0.0)).round() as u8
    }
}

/// A 5-bit colour widened to 8 bits as the game's pictures are; between two of them, evenly.
fn eight_bits_of(v: f32) -> f32 {
    let v = v.clamp(0.0, 31.0);
    let n = v.floor() as u32;
    let wide = |n: u32| (n << 3 | n >> 2) as f32;
    if n >= 31 { 255.0 } else { wide(n) + (v - n as f32) * (wide(n + 1) - wide(n)) }
}

/// The other way: an 8-bit colour in 5-bit steps, whole at the game's own.
fn five_bits_of(v: u8) -> f32 {
    let wide = |n: u32| n << 3 | n >> 2;
    let n = (0..31).rev().find(|&n| wide(n) <= v as u32).unwrap_or(0);
    if v == 255 { 31.0 } else { n as f32 + (v as u32 - wide(n)) as f32 / (wide(n + 1) - wide(n)) as f32 }
}

fn catmull_rom(t: f64) -> f64 {
    let t = t.abs();
    if t < 1.0 {
        1.5 * t * t * t - 2.5 * t * t + 1.0
    } else if t < 2.0 {
        -0.5 * t * t * t + 2.5 * t * t - 4.0 * t + 2.0
    } else {
        0.0
    }
}

/// The square of the way from every cell to the nearest one of `on` (Felzenszwalb and Huttenlocher's distance transform:
/// down, then across).
fn squares_to(on: &[bool], w: usize, h: usize) -> Vec<f32> {
    let mut d: Vec<f32> = on.iter().map(|&o| if o { 0.0 } else { 1e12 }).collect();
    let mut line = vec![0f32; w.max(h)];
    let mut out = line.clone();
    for x in 0..w {
        (0..h).for_each(|y| line[y] = d[y * w + x]);
        squares_along(&line[..h], &mut out[..h]);
        (0..h).for_each(|y| d[y * w + x] = out[y]);
    }
    for row in d.chunks_exact_mut(w) {
        squares_along(row, &mut out[..w]);
        row.copy_from_slice(&out[..w]);
    }
    d
}

/// One line of it: the lowest of the parabolas standing on `f`, at each place.
fn squares_along(f: &[f32], out: &mut [f32]) {
    let sq = |n: usize| (n * n) as f32;
    // The parabolas that are lowest somewhere, left to right, and where each begins to be.
    let mut lowest: Vec<(usize, f32)> = vec![(0, f32::NEG_INFINITY)];
    for q in 1..f.len() {
        let mut from = f32::NEG_INFINITY;
        while let Some(&(p, began)) = lowest.last() {
            let meets = ((f[q] + sq(q)) - (f[p] + sq(p))) / (2.0 * q as f32 - 2.0 * p as f32);
            if meets > began {
                from = meets;
                break;
            }
            lowest.pop();
        }
        lowest.push((q, from));
    }
    let mut k = 0;
    for (q, o) in out.iter_mut().enumerate() {
        while lowest.get(k + 1).is_some_and(|l| l.1 < q as f32) {
            k += 1;
        }
        let way = q as f32 - lowest[k].0 as f32;
        *o = way * way + f[lowest[k].0];
    }
}
